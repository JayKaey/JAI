//! The PC's webcams, through Media Foundation's source reader on Windows and Video4Linux2 on
//! Linux: for the HUD's small CAMERA block, which reads one only while Sir has the block open
//! (`start` … `stop`), and for Room camera while he watches (`watch`). A webcam is read by one
//! of them at a time; on Linux `share` carries its pictures on to other programs as well.
//!
//! `CAMERA SOURCE: [ DEFAULT CAMERA v ]` lists the capture devices (`devices`).
#[cfg(target_os = "linux")]
#[path = "camera_share.rs"]
pub mod share;

use eframe::egui::ColorImage;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

struct Feed {
    frame: Option<Arc<ColorImage>>,
    status: String,
    devices: Vec<String>,
}

static FEED: LazyLock<Mutex<Feed>> = LazyLock::new(|| Mutex::new(Feed { frame: None, status: "OFF".into(), devices: Vec::new() }));
static RUNNING: AtomicBool = AtomicBool::new(false);
static SEQ: AtomicU64 = AtomicU64::new(0);
/// Held by whoever reads a webcam: it sends its pictures to one reader.
static READER: Mutex<()> = Mutex::new(());
/// Someone waits for it who also looks at the pictures (`share` only carries them on).
static WANTED: AtomicBool = AtomicBool::new(false);

fn feed() -> MutexGuard<'static, Feed> {
    FEED.lock().unwrap_or_else(|e| e.into_inner())
}

fn reader() -> MutexGuard<'static, ()> {
    WANTED.store(true, Ordering::Release);
    let reader = READER.lock().unwrap_or_else(|e| e.into_inner());
    WANTED.store(false, Ordering::Release);
    reader
}

/// Capture devices by friendly name (enumerated in the background; empty until then).
pub fn devices() -> Vec<String> {
    feed().devices.clone()
}

/// Enumerates the capture devices on a helper thread.
pub fn refresh_devices() {
    std::thread::spawn(|| {
        let list = platform::enumerate();
        feed().devices = list;
        crate::gui::refresh();
    });
}

/// The webcams there are right now.
pub fn connected() -> Vec<String> {
    platform::enumerate()
}

pub fn is_running() -> bool {
    RUNNING.load(Ordering::Acquire)
}

/// "LIVE", "STARTING", "NO CAMERA", "OFF" …
pub fn status() -> String {
    feed().status.clone()
}

/// The newest frame and its sequence number.
pub fn frame() -> Option<(u64, Arc<ColorImage>)> {
    feed().frame.clone().map(|f| (SEQ.load(Ordering::Acquire), f))
}

/// Starts capturing from device `index` (0 = the default camera).
pub fn start(index: usize) {
    if RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    feed().status = "STARTING".into();
    std::thread::Builder::new()
        .name("jai-camera".into())
        .spawn(move || {
            let reader = reader();
            let result = platform::capture(index, None, &mut |picture, _| {
                if let Some(image) = picture() {
                    SEQ.fetch_add(1, Ordering::AcqRel);
                    let mut f = feed();
                    f.frame = Some(Arc::new(image));
                    f.status = "LIVE".into();
                    drop(f);
                    crate::gui::refresh();
                }
                RUNNING.load(Ordering::Acquire)
            });
            drop(reader);
            let mut f = feed();
            f.status = match result {
                Ok(()) => "OFF".into(),
                Err(e) => {
                    tracing::warn!("[CAMERA] {e}");
                    e
                }
            };
            f.frame = None;
            drop(f);
            RUNNING.store(false, Ordering::Release);
            crate::gui::refresh();
        })
        .ok();
}

/// Stops the capture (the thread releases the device after its current frame).
pub fn stop() {
    RUNNING.store(false, Ordering::Release);
}

/// A picture the webcam just sent, decoded when it is asked for.
type Picture<'a> = dyn Fn() -> Option<ColorImage> + 'a;
/// Motor commands stay on the capture thread, on the very device sending these pictures. Zero
/// on both axes returns to centre.
type Motor<'a> = dyn Fn(i32, i32) -> Result<(), String> + 'a;
/// Whether to go on.
type FrameHandler<'a> = dyn FnMut(&Picture<'_>, &Motor<'_>) -> bool + 'a;

/// Reads the webcam `device` for as long as `frames` says so. The small Camera block, showing
/// the same webcam, gives way: Room camera has the picture.
pub fn watch(device: &str, frames: &mut FrameHandler<'_>) -> Result<(), String> {
    stop();
    let _reader = reader();
    platform::capture(0, Some(device), frames)
}

/// The pictures have to come quickly, though they are darker for it: a hand steers by them. (By
/// dim light a webcam exposes longer and sends fewer, unless it is told not to.)
pub static QUICK: AtomicBool = AtomicBool::new(false);

/// Tells a webcam that may be slow about `QUICK`, and gives it its way back afterwards.
#[derive(Default)]
struct Pace {
    quick: bool,
    may_be_slow: bool,
}

impl Pace {
    fn keep(&mut self, quick: bool, get: impl Fn() -> Option<i32>, set: impl Fn(i32)) {
        if std::mem::replace(&mut self.quick, quick) == quick {
            return;
        }
        if quick {
            self.may_be_slow = get() == Some(1);
        }
        if self.may_be_slow {
            tracing::info!("[camera] The webcam {}", if quick { "sends quick pictures, by dim light too" } else { "may take its time again" });
            set(i32::from(!quick));
        }
    }
}

/// The name of the webcam he shares with other programs (`share`), as they list it.
pub const SHARED: &str = "J.A.I. Camera";

fn select(index: usize, wanted: Option<&str>, names: impl Iterator<Item = String>) -> Result<usize, String> {
    let Some(wanted) = wanted else { return Ok(index) };
    let mut matching = names.enumerate().filter(|(_, s)| s == wanted);
    let (found, _) = matching.next().ok_or("Selected webcam is disconnected.")?;
    if matching.next().is_some() {
        return Err("Two webcams have the same name. Disconnect one to select safely.".into());
    }
    Ok(found)
}

const FIXED: &str = "This webcam doesn't offer motor control over USB.";

fn target(current: i32, delta: i32, min: i32, max: i32, step: i32) -> Result<i32, String> {
    if min >= max || step <= 0 {
        return Err(FIXED.into());
    }
    let d = if delta == 0 { 0 } else { current.saturating_add(delta) }.clamp(min, max);
    let steps = (i64::from(d) - i64::from(min) + i64::from(step / 2)) / i64::from(step);
    let value = (i64::from(min) + steps * i64::from(step)).min(i64::from(max)) as i32;
    if delta != 0 && value == current {
        return Err("Camera has reached its limit.".into());
    }
    Ok(value)
}

pub fn rgb(y: u8, u: u8, v: u8) -> [u8; 3] {
    let (u, v) = (i32::from(u) - 128, i32::from(v) - 128);
    let c = 298 * (i32::from(y) - 16) + 128;
    [c + 409 * v, c - 100 * u - 208 * v, c + 516 * u].map(|x| (x >> 8).clamp(0, 255) as u8)
}

/// BGRA / BGRX rows → an RGBA image, every second pixel when wider than 1280 px.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn bgra_to_image(data: &[u8], width: usize, height: usize, pitch: isize) -> Option<ColorImage> {
    if width == 0 || height == 0 {
        return None;
    }
    let step = if width > 1280 { 2 } else { 1 };
    let (w, h) = (width / step, height / step);
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = (y * step) as isize * pitch;
        let start = if pitch < 0 { (data.len() as isize + row + pitch) as usize } else { row as usize };
        for x in 0..w {
            let i = start + x * step * 4;
            let px = data.get(i..i + 4)?;
            rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
    }
    Some(ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

#[cfg(windows)]
mod platform {
    use super::bgra_to_image;
    use windows::core::{Interface, PWSTR};
    use windows::Win32::Media::DirectShow::{IAMCameraControl, CameraControl_Pan, CameraControl_Tilt, CameraControl_Flags_Manual};
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED};

    struct Session;

    impl Session {
        fn open() -> Result<Self, String> {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| format!("Media Foundation unavailable: {e}"))?;
            }
            Ok(Self)
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            unsafe {
                let _ = MFShutdown();
                CoUninitialize();
            }
        }
    }

    fn activates() -> Result<Vec<IMFActivate>, String> {
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 1).map_err(|e| e.to_string())?;
            let attrs = attrs.ok_or("no attributes")?;
            attrs.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID).map_err(|e| e.to_string())?;
            let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
            let mut count = 0u32;
            MFEnumDeviceSources(&attrs, &mut list, &mut count).map_err(|e| e.to_string())?;
            let mut out = Vec::new();
            if !list.is_null() {
                for i in 0..count as usize {
                    if let Some(a) = (*list.add(i)).take() {
                        out.push(a);
                    }
                }
                CoTaskMemFree(Some(list as *const _));
            }
            Ok(out)
        }
    }

    fn name_of(a: &IMFActivate) -> String {
        unsafe {
            let mut name = PWSTR::null();
            let mut len = 0u32;
            if a.GetAllocatedString(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &mut name, &mut len).is_err() || name.is_null() {
                return "Camera".into();
            }
            let text = name.to_string().unwrap_or_else(|_| "Camera".into());
            CoTaskMemFree(Some(name.0 as *const _));
            text
        }
    }

    pub fn enumerate() -> Vec<String> {
        let Ok(_session) = Session::open() else { return Vec::new() };
        activates().map(|list| list.iter().map(name_of).collect()).unwrap_or_default()
    }

    fn aim(source: &IMFMediaSource, x: i32, y: i32) -> Result<(), String> {
        let control: IAMCameraControl = source.cast().map_err(|_| super::FIXED)?;
        for (property, degrees) in [(CameraControl_Pan.0, x), (CameraControl_Tilt.0, y)] {
            if degrees == 0 && (x != 0 || y != 0) {
                continue;
            }
            let (mut min, mut max, mut step, mut default, mut flags, mut current) = (0, 0, 0, 0, 0, 0);
            // SAFETY: all values are local to the COM thread which owns the media source.
            unsafe {
                control.GetRange(property, &mut min, &mut max, &mut step, &mut default, &mut flags).map_err(|_| super::FIXED)?;
                control.Get(property, &mut current, &mut flags).map_err(|_| super::FIXED)?;
                let value = super::target(current, degrees, min, max, step)?;
                control.Set(property, value, CameraControl_Flags_Manual.0).map_err(|_| super::FIXED)?;
            }
        }
        Ok(())
    }

    /// The webcam, shared: Windows lets another program (a video call) have it as well when it
    /// is opened to be read only. One with motors is opened for itself, or it could not be aimed.
    unsafe fn source(activate: &IMFActivate) -> Result<IMFMediaSource, String> {
        // MF_DEVSOURCE_ATTRIBUTE_FRAMESERVER_SHARE_MODE (mfidl.h), 1: shared.
        const SHARE_MODE: windows::core::GUID = windows::core::GUID::from_u128(0x44d1a9bc_2999_4238_ae43_0730ceb2ab1b);
        let _ = activate.SetUINT32(&SHARE_MODE, 1);
        if let Ok(shared) = activate.ActivateObject::<IMFMediaSource>() {
            let moves = shared.cast::<IAMCameraControl>().is_ok_and(|control| {
                let (mut min, mut max, mut step, mut default, mut flags) = (0, 0, 0, 0, 0);
                control.GetRange(CameraControl_Pan.0, &mut min, &mut max, &mut step, &mut default, &mut flags).is_ok()
            });
            if !moves {
                return Ok(shared);
            }
            let _ = activate.ShutdownObject();
        }
        let _ = activate.DeleteItem(&SHARE_MODE);
        activate.ActivateObject().map_err(|_| "Another program is using this webcam.".into())
    }

    pub fn capture(index: usize, wanted: Option<&str>, on_frame: &mut super::FrameHandler<'_>) -> Result<(), String> {
        let _session = Session::open()?;
        let list = activates()?;
        let index = super::select(index, wanted, list.iter().map(name_of))?;
        let activate = list.get(index).ok_or("NO CAMERA")?;
        unsafe {
            let source = source(activate)?;
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 1).map_err(|e| e.to_string())?;
            let attrs = attrs.ok_or("no attributes")?;
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).map_err(|e| e.to_string())?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, &attrs).map_err(|e| e.to_string())?;
            let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            let wanted = MFCreateMediaType().map_err(|e| e.to_string())?;
            wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| e.to_string())?;
            wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(|e| e.to_string())?;
            reader.SetCurrentMediaType(stream, None, &wanted).map_err(|e| format!("RGB32 unsupported ({e})"))?;
            let current = reader.GetCurrentMediaType(stream).map_err(|e| e.to_string())?;
            let size = current.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|e| e.to_string())?;
            let (width, height) = ((size >> 32) as usize, (size & 0xFFFF_FFFF) as usize);
            let default_stride = current.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32 as isize).unwrap_or((width * 4) as isize);
            // KSPROPERTY_CAMERACONTROL_AUTO_EXPOSURE_PRIORITY (ksmedia.h).
            const PRIORITY: i32 = 19;
            let control = source.cast::<IAMCameraControl>().ok();
            let get = || {
                let (mut value, mut flags) = (0, 0);
                control.as_ref()?.Get(PRIORITY, &mut value, &mut flags).ok().map(|_| value)
            };
            let set = |value| drop(control.as_ref().map(|control| control.Set(PRIORITY, value, CameraControl_Flags_Manual.0)));
            let mut pace = super::Pace::default();
            loop {
                pace.keep(super::QUICK.load(super::Ordering::Acquire), get, set);
                let mut flags = 0u32;
                let mut sample: Option<IMFSample> = None;
                reader.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample)).map_err(|e| e.to_string())?;
                if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 | MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
                    break;
                }
                let Some(sample) = sample else { continue };
                let buffer = sample.ConvertToContiguousBuffer().map_err(|e| e.to_string())?;
                let picture = || match buffer.cast::<IMF2DBuffer>() {
                    Ok(b2) => {
                        let mut scan0: *mut u8 = std::ptr::null_mut();
                        let mut pitch = 0i32;
                        b2.Lock2D(&mut scan0, &mut pitch).ok()?;
                        let len = pitch.unsigned_abs() as usize * height;
                        // A negative pitch: scan line 0 is the top row, stored last.
                        let base = if pitch < 0 { scan0.offset(pitch as isize * (height as isize - 1)) } else { scan0 };
                        let data = std::slice::from_raw_parts(base, len);
                        let image = bgra_to_image(data, width, height, pitch as isize);
                        let _ = b2.Unlock2D();
                        image
                    }
                    Err(_) => {
                        let mut ptr: *mut u8 = std::ptr::null_mut();
                        let mut length = 0u32;
                        buffer.Lock(&mut ptr, None, Some(&mut length)).ok()?;
                        let data = std::slice::from_raw_parts(ptr, length as usize);
                        let image = bgra_to_image(data, width, height, default_stride);
                        let _ = buffer.Unlock();
                        image
                    }
                };
                if !on_frame(&picture, &|x, y| aim(&source, x, y)) {
                    break;
                }
            }
            pace.keep(false, get, set);
            let _ = source.Shutdown();
        }
        Ok(())
    }
}

/// Video4Linux2 through ioctls on /dev/video*: MJPEG when the camera offers it, else YUYV.
#[cfg(not(windows))]
mod platform {
    use eframe::egui::ColorImage;
    use std::cell::Cell;
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

    pub(super) const fn ioc(dir: u32, nr: u32, size: usize) -> libc::c_ulong {
        ((dir << 30) | ((size as u32) << 16) | (0x56 << 8) | nr) as libc::c_ulong
    }
    pub(super) const QUERYCAP: libc::c_ulong = ioc(2, 0, size_of::<Capability>());
    pub(super) const S_FMT: libc::c_ulong = ioc(3, 5, size_of::<Format>());
    #[cfg(target_os = "linux")]
    const TRY_FMT: libc::c_ulong = ioc(3, 64, size_of::<Format>());
    const REQBUFS: libc::c_ulong = ioc(3, 8, size_of::<RequestBuffers>());
    const QUERYBUF: libc::c_ulong = ioc(3, 9, size_of::<Buffer>());
    const QBUF: libc::c_ulong = ioc(3, 15, size_of::<Buffer>());
    const DQBUF: libc::c_ulong = ioc(3, 17, size_of::<Buffer>());
    const STREAMON: libc::c_ulong = ioc(1, 18, 4);
    const STREAMOFF: libc::c_ulong = ioc(1, 19, 4);
    const CAPTURE: u32 = 1;
    const MMAP: u32 = 1;
    pub(super) const MJPEG: u32 = u32::from_le_bytes(*b"MJPG");
    const YUYV: u32 = u32::from_le_bytes(*b"YUYV");

    /// How a webcam sends its pictures: the pixel format, the width and the height.
    pub(super) type Form = (u32, u32, u32);
    /// The forms he can read, the better one first.
    pub(super) const FORMS: [Form; 2] = [(MJPEG, 1280, 720), (YUYV, 640, 480)];

    /// linux/videodev2.h `struct v4l2_capability` (104 bytes).
    #[repr(C)]
    pub(super) struct Capability {
        driver: [u8; 16],
        pub card: [u8; 32],
        bus_info: [u8; 32],
        version: u32,
        capabilities: u32,
        device_caps: u32,
        reserved: [u32; 3],
    }

    /// `struct v4l2_format` with the pixel-format member of its union (208 bytes on 64-bit).
    #[repr(C)]
    pub(super) struct Format {
        kind: u32,
        _pad: u32,
        width: u32,
        height: u32,
        pixelformat: u32,
        field: u32,
        bytesperline: u32,
        sizeimage: u32,
        rest: [u32; 44],
    }

    impl Format {
        /// Pictures of `form`, one after the other, for the buffers of `kind`.
        pub(super) fn of(kind: u32, (pixelformat, width, height): Form) -> Self {
            Self { kind, width, height, pixelformat, field: 1, ..zeroed() }
        }
    }

    /// `struct v4l2_requestbuffers` (20 bytes).
    #[repr(C)]
    struct RequestBuffers {
        count: u32,
        kind: u32,
        memory: u32,
        capabilities: u32,
        flags: u8,
        reserved: [u8; 3],
    }

    /// `struct v4l2_buffer` (88 bytes on 64-bit); `offset` is the `m` union.
    #[repr(C)]
    struct Buffer {
        index: u32,
        kind: u32,
        bytesused: u32,
        flags: u32,
        field: u32,
        _pad: u32,
        timestamp: [i64; 2],
        timecode: [u8; 16],
        sequence: u32,
        memory: u32,
        offset: u64,
        length: u32,
        reserved2: u32,
        request_fd: u32,
        _pad2: u32,
    }

    pub(super) fn zeroed<T>() -> T {
        // SAFETY: only used for the plain-integer ioctl structs above, for which zero is valid.
        unsafe { std::mem::zeroed() }
    }

    pub(super) fn ioctl<T>(fd: &OwnedFd, request: libc::c_ulong, arg: &mut T) -> io::Result<()> {
        // SAFETY: `arg` is a live repr(C) struct of the size the request number encodes.
        if unsafe { libc::ioctl(fd.as_raw_fd(), request as _, arg as *mut T) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn open(path: &str, flags: libc::c_int) -> Result<OwnedFd, String> {
        let c = std::ffi::CString::new(path).map_err(|e| e.to_string())?;
        // SAFETY: a valid C string; the descriptor is owned right away.
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC | flags) };
        if fd < 0 {
            return Err(format!("CAMERA BUSY ({})", io::Error::last_os_error()));
        }
        // SAFETY: just opened, owned by nothing else.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    /// (device node, name, whether it sends pictures now) of every video node, /dev/video0 first.
    pub(super) fn every_node() -> Vec<(String, String, bool)> {
        let mut numbers: Vec<u32> = std::fs::read_dir("/dev").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.strip_prefix("video")?.parse().ok()).collect();
        numbers.sort_unstable();
        numbers
            .into_iter()
            .filter_map(|n| {
                let path = format!("/dev/video{n}");
                let fd = open(&path, 0).ok()?;
                let mut cap: Capability = zeroed();
                ioctl(&fd, QUERYCAP, &mut cap).ok()?;
                let caps = if cap.capabilities & 0x8000_0000 != 0 { cap.device_caps } else { cap.capabilities };
                let name = String::from_utf8_lossy(&cap.card).trim_end_matches('\0').to_string();
                Some((path, name, caps & 1 != 0))
            })
            .collect()
    }

    /// (device node, name) of the webcams: metadata nodes and his own shared one left out.
    fn nodes() -> Vec<(String, String)> {
        every_node().into_iter().filter(|(_, name, sends)| *sends && name != super::SHARED).map(|(path, name, _)| (path, name)).collect()
    }

    pub fn enumerate() -> Vec<String> {
        nodes().into_iter().map(|(_, name)| name).collect()
    }

    /// The form the webcam `device` sends its pictures in, asked without touching a stream of its.
    #[cfg(target_os = "linux")]
    pub(super) fn form(device: &str) -> Option<Form> {
        let (path, _) = nodes().into_iter().find(|(_, name)| name == device)?;
        let fd = open(&path, 0).ok()?;
        FORMS.into_iter().find_map(|form| {
            let mut format = Format::of(CAPTURE, form);
            (ioctl(&fd, TRY_FMT, &mut format).is_ok() && format.pixelformat == form.0).then_some((form.0, format.width, format.height))
        })
    }

    /// RGB from packed YUYV (BT.601, limited range); None when the buffer is too short.
    fn yuyv_to_rgb(data: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
        let data = data.get(..width * height * 2)?;
        Some(data.chunks_exact(4).flat_map(|quad| [super::rgb(quad[0], quad[1], quad[3]), super::rgb(quad[2], quad[1], quad[3])]).flatten().collect())
    }

    fn decode(data: &[u8], (kind, width, height): Form) -> Option<ColorImage> {
        if kind == MJPEG {
            let image = image::load_from_memory_with_format(data, image::ImageFormat::Jpeg).ok()?.into_rgb8();
            return Some(ColorImage::from_rgb([image.width() as usize, image.height() as usize], image.as_raw()));
        }
        let (width, height) = (width as usize, height as usize);
        yuyv_to_rgb(data, width, height).map(|rgb| ColorImage::from_rgb([width, height], &rgb))
    }

    /// Who has the webcam: Linux gives its pictures to one program at a time. (PipeWire holds
    /// every webcam open without reading it.)
    fn taken(path: &str) -> String {
        let me = std::process::id();
        let owners = crate::kit_pc::file_owners(path.as_ref()).unwrap_or_default();
        let who = owners.into_iter().find(|(pid, name)| *pid != me && !matches!(name.as_str(), "pipewire" | "wireplumber")).map(|(_, name)| name);
        format!("{} is using this webcam.", who.as_deref().unwrap_or("Another program"))
    }

    struct Mapped(*mut libc::c_void, usize);

    impl Drop for Mapped {
        fn drop(&mut self) {
            // SAFETY: the pointer and length came from one successful mmap.
            unsafe { libc::munmap(self.0, self.1) };
        }
    }

    fn aim(fd: &OwnedFd, x: i32, y: i32) -> Result<(), String> {
        // v4l2_control and v4l2_queryctrl, as in linux/videodev2.h. Pan and
        // tilt are absolute arc seconds. Respect each driver's granularity.
        #[repr(C)]
        struct Query {
            id: u32, kind: u32, name: [u8; 32], min: i32, max: i32, step: i32, default: i32, flags: u32, reserved: [u32; 2],
        }
        for (id, degrees) in [(0x009a_0908, x), (0x009a_0909, y)] {
            if degrees == 0 && (x != 0 || y != 0) {
                continue;
            }
            let mut query = Query { id, ..zeroed() };
            ioctl(fd, ioc(3, 36, size_of::<Query>()), &mut query).map_err(|_| super::FIXED)?;
            let mut value = [id as i32, 0];
            ioctl(fd, ioc(3, 27, 8), &mut value).map_err(|_| super::FIXED)?;
            value[1] = super::target(value[1], degrees * 3600, query.min, query.max, query.step)?;
            ioctl(fd, ioc(3, 28, 8), &mut value).map_err(|_| super::FIXED)?;
        }
        Ok(())
    }

    pub fn capture(index: usize, wanted: Option<&str>, on_frame: &mut super::FrameHandler<'_>) -> Result<(), String> {
        let nodes = nodes();
        let index = super::select(index, wanted, nodes.iter().map(|(_, name)| name.clone()))?;
        let (path, _) = nodes.get(index).ok_or("NO CAMERA")?;
        let fd = open(path, 0)?;
        let refused = |what: &str, e: io::Error| if e.raw_os_error() == Some(libc::EBUSY) { taken(path) } else { format!("{what} ({e})") };
        let mut chosen = None;
        for form in FORMS {
            let mut format = Format::of(CAPTURE, form);
            match ioctl(&fd, S_FMT, &mut format) {
                Ok(()) if format.pixelformat == form.0 => {
                    chosen = Some((form.0, format.width, format.height));
                    break;
                }
                Err(e) if e.raw_os_error() == Some(libc::EBUSY) => return Err(taken(path)),
                _ => {}
            }
        }
        let form = chosen.ok_or("CAMERA FORMAT UNSUPPORTED")?;
        let mut request: RequestBuffers = zeroed();
        (request.count, request.kind, request.memory) = (4, CAPTURE, MMAP);
        ioctl(&fd, REQBUFS, &mut request).map_err(|e| refused("CAMERA BUFFERS", e))?;
        let mut maps = Vec::new();
        for index in 0..request.count {
            let mut buf: Buffer = zeroed();
            (buf.index, buf.kind, buf.memory) = (index, CAPTURE, MMAP);
            ioctl(&fd, QUERYBUF, &mut buf).map_err(|e| e.to_string())?;
            // SAFETY: maps the driver's own buffer at the offset it reported; checked below.
            let ptr = unsafe { libc::mmap(std::ptr::null_mut(), buf.length as usize, libc::PROT_READ, libc::MAP_SHARED, fd.as_raw_fd(), buf.offset as libc::off_t) };
            if ptr == libc::MAP_FAILED {
                return Err(std::io::Error::last_os_error().to_string());
            }
            maps.push(Mapped(ptr, buf.length as usize));
            ioctl(&fd, QBUF, &mut buf).map_err(|e| e.to_string())?;
        }
        let mut on = CAPTURE as i32;
        ioctl(&fd, STREAMON, &mut on).map_err(|e| refused("CAMERA BUSY", e))?;
        let bad = Cell::new(0);
        // V4L2_CID_EXPOSURE_AUTO_PRIORITY, with VIDIOC_G_CTRL and VIDIOC_S_CTRL.
        const PRIORITY: i32 = 0x009a_0903;
        let get = || {
            let mut value = [PRIORITY, 0];
            ioctl(&fd, ioc(3, 27, 8), &mut value).ok().map(|_| value[1])
        };
        let set = |value| drop(ioctl(&fd, ioc(3, 28, 8), &mut [PRIORITY, value]));
        let mut pace = super::Pace::default();
        let result = loop {
            pace.keep(super::QUICK.load(super::Ordering::Acquire), get, set);
            let mut ready = libc::pollfd { fd: fd.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: one valid pollfd.
            if unsafe { libc::poll(&mut ready, 1, 3000) } <= 0 {
                break Err("CAMERA STOPPED".to_string());
            }
            let mut buf: Buffer = zeroed();
            (buf.kind, buf.memory) = (CAPTURE, MMAP);
            if let Err(e) = ioctl(&fd, DQBUF, &mut buf) {
                break Err(e.to_string());
            }
            let map = &maps[buf.index as usize];
            // SAFETY: the mapping is `map.1` bytes long and stays alive until `maps` drops.
            let data = unsafe { std::slice::from_raw_parts(map.0 as *const u8, (buf.bytesused as usize).min(map.1)) };
            #[cfg(target_os = "linux")]
            super::share::pass(&nodes[index].1, form, data);
            let picture = || {
                let image = decode(data, form);
                bad.set(if image.is_some() { 0 } else { bad.get() + 1 });
                image
            };
            let more = on_frame(&picture, &|x, y| aim(&fd, x, y));
            let _ = ioctl(&fd, QBUF, &mut buf);
            if !more {
                break Ok(());
            }
            if bad.get() > 30 {
                break Err("CAMERA SENDS BAD FRAMES".to_string());
            }
        };
        pace.keep(false, get, set);
        let _ = ioctl(&fd, STREAMOFF, &mut on);
        result
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn v4l2_structs_match_videodev2_h_and_yuyv_converts() {
            assert_eq!(size_of::<Capability>(), 104);
            assert_eq!(size_of::<Format>(), 208);
            assert_eq!(size_of::<RequestBuffers>(), 20);
            assert_eq!(size_of::<Buffer>(), 88);
            assert_eq!(QUERYCAP, 0x8068_5600);
            assert_eq!(S_FMT, 0xC0D0_5605);
            assert_eq!(DQBUF, 0xC058_5611);
            // Two pixels: white (Y 235) and black (Y 16) with neutral chroma.
            assert_eq!(yuyv_to_rgb(&[235, 128, 16, 128], 2, 1).unwrap(), [255, 255, 255, 0, 0, 0]);
            assert!(yuyv_to_rgb(&[0; 3], 2, 1).is_none());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_camera_uses_the_named_device_and_bounded_motor_steps() {
        let cameras = ["side", "front", "side"].map(String::from);
        assert_eq!(select(0, Some("front"), cameras.clone().into_iter()), Ok(1));
        assert!(select(0, Some("missing"), cameras.clone().into_iter()).is_err());
        assert!(select(0, Some("side"), cameras.into_iter()).is_err());
        assert_eq!(target(8, 8, -10, 10, 1), Ok(10));
        assert_eq!(target(-8, -8, -10, 10, 1), Ok(-10));
        assert_eq!(target(-10, 0, -10, 10, 1), Ok(0));
        assert_eq!(target(0, 7*3600, -36000, 36000, 7200), Ok(8*3600));
        assert!(target(10, 1, -10, 10, 1).is_err());
        assert!(target(0, 5, 0, 0, 0).is_err());
    }

    #[test]
    fn a_webcam_is_quick_while_a_hand_steers_and_as_before_afterwards() {
        let told = |allowed: i32| {
            let value = std::cell::Cell::new(allowed);
            let mut pace = Pace::default();
            [false, true, true, false, false, true, false].map(|quick| {
                pace.keep(quick, || Some(value.get()), |v| value.set(v));
                value.get()
            })
        };
        assert_eq!(told(1), [1, 0, 0, 1, 1, 0, 1]);
        // One that is never slow is left alone.
        assert_eq!(told(0), [0; 7]);
    }

    #[test]
    fn bgra_rows_convert_to_rgba_in_both_orientations() {
        // 2 × 2: top row blue, red; bottom row green, white (BGRA).
        let top_down = [255, 0, 0, 0, 0, 0, 255, 0, 0, 255, 0, 0, 255, 255, 255, 0];
        let img = bgra_to_image(&top_down, 2, 2, 8).unwrap();
        assert_eq!(img.pixels[0], eframe::egui::Color32::from_rgb(0, 0, 255));
        assert_eq!(img.pixels[1], eframe::egui::Color32::from_rgb(255, 0, 0));
        // Bottom-up storage (negative pitch): the last stored row is the top.
        let bottom_up = [0, 255, 0, 0, 255, 255, 255, 0, 255, 0, 0, 0, 0, 0, 255, 0];
        let img = bgra_to_image(&bottom_up, 2, 2, -8).unwrap();
        assert_eq!(img.pixels[0], eframe::egui::Color32::from_rgb(0, 0, 255));
        assert_eq!(img.pixels[3], eframe::egui::Color32::WHITE);
        assert!(bgra_to_image(&top_down, 3, 3, 12).is_none(), "short buffers are rejected");
    }
}
