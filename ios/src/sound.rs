//! The app's one sound engine: the microphone, his voice, and the PC's sound. Hands-free it runs without a pause, also behind
//! other apps and with the screen off, beside whatever else the phone plays; so it is never let go between two sentences.
//! What takes the microphone away (a call, Siri, headphones) gives it back here, and until then the page says that he hears
//! nothing.

use crate::hub::Hub;
use crate::{device, wav};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, AnyThread};
use objc2_av_foundation::AVPlayer;
use objc2_avf_audio::{
    AVAudioApplication, AVAudioEngine, AVAudioEngineConfigurationChangeNotification, AVAudioFormat, AVAudioPCMBuffer, AVAudioPlayerNode, AVAudioPlayerNodeBufferOptions, AVAudioSession, AVAudioSessionCategoryOptions,
    AVAudioSessionCategoryPlayAndRecord, AVAudioSessionCategoryPlayback, AVAudioSessionInterruptionNotification, AVAudioSessionMediaServicesWereResetNotification, AVAudioSessionModeDefault, AVAudioTime,
};
use objc2_foundation::{NSError, NSNotification, NSNotificationCenter, NSString, NSURL};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

const NOT_ALLOWED: &str = "J.A.I. may not use the microphone: allow it in Settings > J.A.I.";
const TAKEN: &str = "He hears nothing now: a call or another app has the microphone.";

/// What plays one after the other, and how many samples a second it has.
struct Mouth {
    node: Retained<AVAudioPlayerNode>,
    rate: u32,
}

struct Engine {
    engine: Retained<AVAudioEngine>,
    /// His voice, and what J.A.I. inside the app plays by himself.
    voice: Mouth,
    #[cfg(feature = "inside")]
    inner: Mouth,
    radio: Option<Retained<AVPlayer>>,
    /// The microphone hangs on it.
    hears: bool,
}

// SAFETY: these are used by one thread at a time, behind the lock of `Sound`.
unsafe impl Send for Engine {}

pub struct Sound {
    hub: OnceLock<Arc<Hub>>,
    engine: Mutex<Option<Engine>>,
    /// The microphone is to be open.
    mic: AtomicBool,
    /// When it gave something last (ms since the start).
    gave: AtomicU64,
    began: Instant,
    ringing: AtomicBool,
}

fn said(e: Retained<NSError>) -> String {
    e.localizedDescription().to_string()
}

/// How the phone's sound is set up: for the microphone beside whatever else plays, or for his voice alone. (Headphones keep
/// their good sound: theirs is never the microphone.)
fn session(mic: bool, alone: bool) -> Result<(), String> {
    let mut options = if alone { AVAudioSessionCategoryOptions::empty() } else { AVAudioSessionCategoryOptions::MixWithOthers };
    if mic {
        options |= AVAudioSessionCategoryOptions::DefaultToSpeaker | AVAudioSessionCategoryOptions::AllowBluetoothA2DP;
    }
    // SAFETY: Apple's own constants and the one session of this app.
    unsafe {
        let kind = if mic { AVAudioSessionCategoryPlayAndRecord } else { AVAudioSessionCategoryPlayback };
        let it = AVAudioSession::sharedInstance();
        it.setCategory_mode_options_error(kind.ok_or("no category")?, AVAudioSessionModeDefault.ok_or("no mode")?, options).map_err(said)?;
        // (A call that rings takes nothing away yet: only one that is answered.)
        let _ = it.setPrefersNoInterruptionsFromSystemAlerts_error(mic);
        it.setActive_error(true).map_err(said)
    }
}

/// Whether another app of the phone's plays something now.
pub fn others_play() -> bool {
    // SAFETY: a plain reading of this app's own session.
    unsafe { AVAudioSession::sharedInstance().isOtherAudioPlaying() }
}

/// Asks Sir for the microphone, the first time. (Never on the main thread: it waits for his answer.)
fn allowed() -> bool {
    let (to, from) = channel();
    let block = RcBlock::new(move |yes: objc2::runtime::Bool| {
        let _ = to.send(yes.as_bool());
    });
    // SAFETY: the block lives until it has answered.
    unsafe { AVAudioApplication::requestRecordPermissionWithCompletionHandler(&block) };
    from.recv_timeout(Duration::from_secs(90)).unwrap_or(false)
}

impl Engine {
    fn new() -> Self {
        // SAFETY: a fresh engine and a node of its own.
        unsafe {
            let engine = AVAudioEngine::new();
            let mouth = || {
                let node = AVAudioPlayerNode::new();
                engine.attachNode(&node);
                Mouth { node, rate: 0 }
            };
            let (voice, _inner) = (mouth(), mouth());
            Self {
                engine,
                voice,
                #[cfg(feature = "inside")]
                inner: _inner,
                radio: None,
                hears: false,
            }
        }
    }

    /// A new one in the old one's place. (One that was there before the microphone knows nothing of it, and one that had it
    /// starts with none no more.) The PC's sound goes on.
    fn anew(kept: &mut Option<Self>) -> &mut Self {
        let radio = kept.take().and_then(|mut was| {
            let _ = catch_unwind(AssertUnwindSafe(|| {
                // SAFETY: the one tap this app lays there.
                unsafe {
                    if was.hears {
                        was.engine.inputNode().removeTapOnBus(0);
                    }
                    was.engine.stop();
                }
            }));
            was.radio.take()
        });
        kept.insert(Self { radio, ..Self::new() })
    }

    /// It leads to the loudspeaker, at so many samples a second.
    fn leads(engine: &AVAudioEngine, mouth: &mut Mouth, rate: u32) -> Option<Retained<AVAudioFormat>> {
        // SAFETY: nodes of this engine, and a format made for them.
        unsafe {
            let form = AVAudioFormat::initStandardFormatWithSampleRate_channels(AVAudioFormat::alloc(), f64::from(rate), 1)?;
            if mouth.rate != rate {
                engine.connect_to_format(&mouth.node, &engine.mainMixerNode(), Some(&form));
                mouth.rate = rate;
            }
            Some(form)
        }
    }

    fn start(&self) -> Result<(), String> {
        // SAFETY: an engine whose nodes are connected.
        unsafe {
            if !self.engine.isRunning() {
                self.engine.prepare();
                self.engine.startAndReturnError().map_err(said)?;
            }
        }
        Ok(())
    }

    /// Plays these samples after what plays already; `again` and again.
    fn plays(&mut self, sound: &[i16], rate: u32, again: bool) -> Result<(), String> {
        let form = Self::leads(&self.engine, &mut self.voice, rate).ok_or("no such sound")?;
        self.start()?;
        Self::put(&self.voice, &form, sound.iter().map(|s| f32::from(*s) / 32_768.0), sound.len(), again)
    }

    fn put(mouth: &Mouth, form: &AVAudioFormat, sound: impl Iterator<Item = f32>, count: usize, again: bool) -> Result<(), String> {
        // SAFETY: the buffer holds as many samples of one channel as are written to it.
        unsafe {
            let piece = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(AVAudioPCMBuffer::alloc(), form, count as u32).ok_or("no room for the sound")?;
            piece.setFrameLength(count as u32);
            let to = piece.floatChannelData();
            if to.is_null() {
                return Err("no room for the sound".into());
            }
            let to = std::slice::from_raw_parts_mut((*to).as_ptr(), count);
            to.iter_mut().zip(sound).for_each(|(to, sample)| *to = sample);
            if again {
                mouth.node.scheduleBuffer_atTime_options_completionHandler(&piece, None, AVAudioPlayerNodeBufferOptions::Loops, std::ptr::null_mut());
            } else {
                mouth.node.scheduleBuffer_completionHandler(&piece, std::ptr::null_mut());
            }
            mouth.node.play();
        }
        Ok(())
    }
}

impl Sound {
    pub fn new() -> Arc<Self> {
        let this = Arc::new(Self { hub: OnceLock::new(), engine: Mutex::default(), mic: AtomicBool::new(false), gave: AtomicU64::new(0), began: Instant::now(), ringing: AtomicBool::new(false) });
        this.watch();
        let of = Arc::clone(&this);
        let _ = std::thread::Builder::new().name("ear's guard".into()).spawn(move || of.guards());
        this
    }

    pub fn for_hub(&self, hub: Arc<Hub>) {
        let _ = self.hub.set(hub);
    }

    fn lock(&self) -> MutexGuard<'_, Option<Engine>> {
        self.engine.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Does this with the engine. Apple's code throws where it is asked at a wrong moment (a call has just taken the
    /// microphone): that engine is given up then, and the next sound gets a new one.
    fn with<R>(&self, does: impl FnOnce(&mut Engine) -> Result<R, String>) -> Result<R, String> {
        let mut kept = self.lock();
        let engine = kept.get_or_insert_with(Engine::new);
        catch_unwind(AssertUnwindSafe(|| does(engine))).unwrap_or_else(|_| {
            Engine::anew(&mut kept);
            Err(TAKEN.into())
        })
    }

    fn now(&self) -> u64 {
        self.began.elapsed().as_millis() as u64
    }

    /// Opens the microphone (and it stays open until it is shut), or shuts it.
    pub fn microphone(self: &Arc<Self>, on: bool) -> Result<(), String> {
        if !on {
            self.mic.store(false, Ordering::Release);
            let mut kept = self.lock();
            if kept.is_some() {
                let radio = Engine::anew(&mut kept).radio.is_some();
                let _ = session(false, radio);
            }
            return Ok(());
        }
        if !allowed() {
            return Err(NOT_ALLOWED.into());
        }
        let was = self.mic.swap(true, Ordering::AcqRel);
        if was && self.now() < self.gave.load(Ordering::Acquire) + 1500 {
            return Ok(());
        }
        // (One that was open stays wanted where a call has it right now: `guards` opens it again as soon as the call lets go.)
        self.opens().inspect_err(|_| self.mic.store(was, Ordering::Release))
    }

    fn opens(self: &Arc<Self>) -> Result<(), String> {
        let (of, to) = (Arc::downgrade(self), self.hub.get().cloned().ok_or("The app is still starting.")?);
        Engine::anew(&mut self.lock());
        self.with(|engine| {
            session(true, false)?;
            // SAFETY: the only tap of a new engine; the samples are read while the block runs.
            unsafe {
                let input = engine.engine.inputNode();
                let form = input.outputFormatForBus(0);
                let rate = form.sampleRate();
                if rate < 8000.0 || form.channelCount() == 0 {
                    return Err(TAKEN.into());
                }
                let block = RcBlock::new(move |piece: NonNull<AVAudioPCMBuffer>, _: NonNull<AVAudioTime>| {
                    let piece = piece.as_ref();
                    let (n, all) = (piece.frameLength() as usize, piece.floatChannelData());
                    if n == 0 || all.is_null() {
                        return;
                    }
                    let sound = std::slice::from_raw_parts((*all).as_ptr(), n);
                    // (A microphone another app has taken gives nothing but noughts.)
                    if sound.iter().any(|s| *s != 0.0) {
                        if let Some(of) = of.upgrade() {
                            of.gave.store(of.now(), Ordering::Release);
                        }
                    }
                    to.hears(sound, rate);
                });
                input.installTapOnBus_bufferSize_format_block(0, 4096, Some(&form), RcBlock::as_ptr(&block));
                engine.hears = true;
            }
            Engine::leads(&engine.engine, &mut engine.voice, 24_000);
            engine.start()
        })?;
        self.gave.store(self.now(), Ordering::Release);
        Ok(())
    }

    /// Looks every second whether the microphone still gives something; where it doesn't, he opens it again, and says so where
    /// he can't.
    fn guards(self: Arc<Self>) {
        let (mut tries, mut next, mut told) = (0u32, 0, false);
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let now = self.now();
            if !self.mic.load(Ordering::Acquire) || now < self.gave.load(Ordering::Acquire) + 3000 {
                if tries > 0 {
                    (tries, told) = (0, false);
                    if let Some(hub) = self.hub.get() {
                        hub.deaf("");
                    }
                }
                continue;
            }
            if now < next {
                continue;
            }
            tries += 1;
            next = now + u64::from(tries.min(10)) * 2000;
            if let Some(hub) = self.hub.get().filter(|_| tries > 1) {
                hub.deaf(TAKEN);
            }
            let _ = self.opens();
            // (Behind another app the phone may refuse it for good: one look at the app, and he hears again.)
            if tries == 6 && !std::mem::replace(&mut told, true) {
                device::notify("J.A.I. hears nothing", "Another app has the microphone. Open J.A.I. once, and he listens again.", 1.0, "jai-deaf", Box::new(|_, _| {}));
            }
        }
    }

    /// The phone changed something about its sound (`all`: everything about it is gone): where he hears nothing since, he opens
    /// the microphone once more.
    fn changed(self: &Arc<Self>, all: bool) {
        let of = Arc::clone(self);
        std::thread::spawn(move || {
            if all {
                of.lock().take();
            }
            // (Headphones take a moment to be there, and a microphone that was just opened one to give something.)
            std::thread::sleep(Duration::from_secs(1));
            if of.mic.load(Ordering::Acquire) && of.now() > of.gave.load(Ordering::Acquire) + 900 {
                let _ = of.opens();
            }
        });
    }

    fn watch(self: &Arc<Self>) {
        // SAFETY: Apple's own names; each block lives as long as the app.
        unsafe {
            for name in [AVAudioSessionInterruptionNotification, Some(AVAudioEngineConfigurationChangeNotification), AVAudioSessionMediaServicesWereResetNotification].into_iter().flatten() {
                let (of, all) = (Arc::downgrade(self), name.to_string().contains("Reset"));
                let block = RcBlock::new(move |_: NonNull<NSNotification>| {
                    if let Some(of) = of.upgrade() {
                        of.changed(all);
                    }
                });
                let seen = NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(name), None, None, &block);
                std::mem::forget(seen);
            }
        }
    }

    /// Plays this after what he is saying already.
    pub fn speak(&self, sound: &[i16], rate: u32) -> Result<(), String> {
        self.with(|engine| {
            // SAFETY: as above.
            if !self.mic.load(Ordering::Acquire) && !unsafe { engine.engine.isRunning() } {
                session(false, engine.radio.is_some())?;
            }
            engine.plays(sound, rate, false)
        })
    }

    pub fn hush(&self) {
        self.ringing.store(false, Ordering::Release);
        let _ = self.with(|engine| {
            // SAFETY: a node of this engine: it lets go of everything that waits.
            unsafe { engine.voice.node.stop() };
            Ok(())
        });
    }

    /// What the PC plays, from this address of the door's; None: no more.
    pub fn radio(&self, from: Option<String>) {
        let _ = self.with(|engine| {
            // SAFETY: a player of its own, which plays from this phone's own door.
            unsafe {
                if let Some(was) = engine.radio.take() {
                    was.pause();
                }
                let Some(url) = from.and_then(|from| NSURL::URLWithString(&NSString::from_str(&from))) else { return Ok(()) };
                // (Alone, where he need not listen beside it: then it stands on the lock screen, with its keys.)
                if !self.mic.load(Ordering::Acquire) {
                    let _ = session(false, true);
                }
                let class = objc2::class!(AVPlayer);
                let player: Retained<AVPlayer> = { let new: objc2::rc::Allocated<AnyObject> = msg_send![class, alloc]; let it: Retained<AnyObject> = msg_send![new, initWithURL: &*url]; Retained::cast_unchecked(it) };
                player.setAutomaticallyWaitsToMinimizeStalling(false);
                player.play();
                engine.radio = Some(player);
            }
            Ok(())
        });
    }

    /// J.A.I. inside the app plays by himself too (a timer that is up, a game's sounds): that sounds from here, a twentieth of a
    /// second at a time and three of them ahead.
    #[cfg(feature = "inside")]
    pub fn speaks_inside(self: &Arc<Self>) {
        const PIECE: usize = cpal::RATE as usize / 20;
        let of = Arc::clone(self);
        let _ = std::thread::Builder::new().name("his own sound".into()).spawn(move || {
            let mut until = Instant::now();
            loop {
                std::thread::sleep(Duration::from_millis(15));
                if !cpal::sounds() {
                    continue;
                }
                while until < Instant::now() + Duration::from_millis(150) {
                    until = until.max(Instant::now()) + Duration::from_millis(50);
                    let mut both = [0.0; PIECE * 2];
                    cpal::mix(&mut both);
                    let played = of.with(|engine| {
                        // SAFETY: as above.
                        if !of.mic.load(Ordering::Acquire) && !unsafe { engine.engine.isRunning() } {
                            let _ = session(false, engine.radio.is_some());
                        }
                        let form = Engine::leads(&engine.engine, &mut engine.inner, cpal::RATE).ok_or("no such sound")?;
                        engine.start()?;
                        Engine::put(&engine.inner, &form, both.chunks(2).map(|s| (s[0] + s[1]) / 2.0), PIECE, false)
                    });
                    if played.is_err() {
                        std::thread::sleep(Duration::from_secs(1));
                    }
                }
            }
        });
    }

    /// Find my phone: it rings until it is hushed, for half a minute at most.
    pub fn ring(self: &Arc<Self>) -> Result<(), String> {
        let (rate, tone) = wav::samples(&wav::ring_tone())?;
        self.hush();
        self.ringing.store(true, Ordering::Release);
        self.with(|engine| {
            if !self.mic.load(Ordering::Acquire) {
                session(false, true)?;
            }
            engine.plays(&tone, rate, true)
        })?;
        let of = Arc::clone(self);
        std::thread::spawn(move || {
            for i in 0..60 {
                if !of.ringing.load(Ordering::Acquire) {
                    break;
                }
                if i % 2 == 0 {
                    device::vibrate();
                }
                let _ = device::torch(i % 2 == 0, 1.0);
                std::thread::sleep(Duration::from_millis(500));
            }
            let _ = device::torch(false, 0.0);
            of.hush();
        });
        Ok(())
    }
}
