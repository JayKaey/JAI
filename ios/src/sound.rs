//! The app's one sound engine: the microphone, his voice, and the PC's sound. Hands-free it runs without a pause, also behind
//! other apps and with the screen off, beside whatever else the phone plays; so it is never let go between two sentences.
//! What takes the microphone away (a call, Siri, headphones) gives it back here, and until then the page says that he hears
//! nothing.

use crate::hub::Hub;
use crate::mp3::Mp3;
use crate::radio::{Does, Radio, Store};
use crate::{device, wav};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_avf_audio::{
    AVAudioApplication, AVAudioEngine, AVAudioEngineConfigurationChangeNotification, AVAudioFormat, AVAudioPCMBuffer, AVAudioPlayerNode, AVAudioPlayerNodeBufferOptions, AVAudioSession, AVAudioSessionCategoryOptions,
    AVAudioSessionCategoryPlayAndRecord, AVAudioSessionCategoryPlayback, AVAudioSessionInterruptionNotification, AVAudioSessionInterruptionOptionKey, AVAudioSessionInterruptionType, AVAudioSessionInterruptionTypeKey, AVAudioSessionMediaServicesWereResetNotification, AVAudioSessionModeDefault, AVAudioSessionRouteChangeNotification, AVAudioSessionRouteChangeReason, AVAudioSessionRouteChangeReasonKey, AVAudioSessionSetActiveOptions, AVAudioTime,
};
use objc2_foundation::{NSError, NSNotification, NSNotificationCenter, NSNumber, NSString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const NOT_ALLOWED: &str = "J.A.I. may not use the microphone: allow it in Settings > J.A.I.";
const TAKEN: &str = "He hears nothing now: a call or another app has the microphone.";

/// What plays one after the other: how many sides it has, and how many samples a second.
struct Mouth {
    node: Retained<AVAudioPlayerNode>,
    sides: u32,
    rate: u32,
}

struct Engine {
    engine: Retained<AVAudioEngine>,
    /// His voice, and what J.A.I. inside the app plays by himself.
    voice: Mouth,
    #[cfg(feature = "inside")]
    inner: Mouth,
    /// What the PC plays, and how much of it lies ready.
    radio: Mouth,
    store: Store,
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
    /// Until when his voice sounds (ms since the start).
    says: AtomicU64,
    /// What the PC plays, here.
    radio: Mutex<Radio>,
    /// Which fetching of it counts: an older one ends by itself. How much of it has come (ms), and whether its line is over.
    turn: AtomicU32,
    came: AtomicU64,
    over: AtomicBool,
}

fn said(e: Retained<NSError>) -> String {
    e.localizedDescription().to_string()
}

/// A number that came with a word of Apple's (nought where it has none).
fn number(note: &NSNotification, name: Option<&'static NSString>) -> usize {
    note.userInfo().zip(name).and_then(|(all, name)| all.objectForKey(name)).and_then(|is| is.downcast::<NSNumber>().ok()).map_or(0, |is| is.as_usize())
}

/// This app has the phone's sound: until it gives that back, whatever it silenced stays silent.
static HAS_IT: AtomicBool = AtomicBool::new(false);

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
        it.setActive_error(true).map_err(said)?;
    }
    HAS_IT.store(true, Ordering::Release);
    Ok(())
}

/// The clock on the wall (s): the other one stands still while the phone sleeps.
fn wall() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs())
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
            let mouth = |sides| {
                let node = AVAudioPlayerNode::new();
                engine.attachNode(&node);
                Mouth { node, sides, rate: 0 }
            };
            let (voice, _inner, radio) = (mouth(1), mouth(1), mouth(2));
            Self {
                engine,
                voice,
                #[cfg(feature = "inside")]
                inner: _inner,
                radio,
                store: Store::default(),
                hears: false,
            }
        }
    }

    /// A new one in the old one's place. (One that was there before the microphone knows nothing of it, and one that had it
    /// starts with none no more.) The PC's sound goes on with its next piece.
    fn anew(kept: &mut Option<Self>) -> &mut Self {
        if let Some(was) = kept.take() {
            let _ = catch_unwind(AssertUnwindSafe(|| {
                // SAFETY: the one tap this app lays there.
                unsafe {
                    if was.hears {
                        was.engine.inputNode().removeTapOnBus(0);
                    }
                    was.engine.stop();
                }
            }));
        }
        kept.insert(Self::new())
    }

    /// It leads to the loudspeaker, at so many samples a second.
    fn leads(engine: &AVAudioEngine, mouth: &mut Mouth, rate: u32) -> Option<Retained<AVAudioFormat>> {
        // SAFETY: nodes of this engine, and a format made for them.
        unsafe {
            let form = AVAudioFormat::initStandardFormatWithSampleRate_channels(AVAudioFormat::alloc(), f64::from(rate), mouth.sides)?;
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
        Self::put(&self.voice, &form, sound.len(), again, |_, n| f32::from(sound[n]) / 32_768.0)
    }

    /// So many samples of each side; `sound`: this side's, and the how manieth.
    fn put(mouth: &Mouth, form: &AVAudioFormat, count: usize, again: bool, sound: impl Fn(usize, usize) -> f32) -> Result<(), String> {
        // SAFETY: the buffer holds as many samples of each side as are written to it.
        unsafe {
            let piece = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(AVAudioPCMBuffer::alloc(), form, count as u32).ok_or("no room for the sound")?;
            piece.setFrameLength(count as u32);
            let to = piece.floatChannelData();
            if to.is_null() {
                return Err("no room for the sound".into());
            }
            for side in 0..mouth.sides as usize {
                let to = std::slice::from_raw_parts_mut((*to.add(side)).as_ptr(), count);
                to.iter_mut().enumerate().for_each(|(n, to)| *to = sound(side, n));
            }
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
        let this = Arc::new(Self { hub: OnceLock::new(), engine: Mutex::default(), mic: AtomicBool::new(false), gave: AtomicU64::new(0), began: Instant::now(), ringing: AtomicBool::new(false), says: AtomicU64::new(0), radio: Mutex::default(), turn: AtomicU32::new(0), came: AtomicU64::new(0), over: AtomicBool::new(false) });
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
                Engine::anew(&mut kept);
                let _ = session(false, self.alone());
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
            // (What may sound beside it is connected before it starts.)
            Engine::leads(&engine.engine, &mut engine.voice, 24_000);
            Engine::leads(&engine.engine, &mut engine.radio, 48_000);
            engine.start()
        })?;
        self.gave.store(self.now(), Ordering::Release);
        Ok(())
    }

    /// Once a second: whether the microphone still gives something, whether the PC's sound goes on, and whether the phone may rest.
    fn guards(self: Arc<Self>) {
        let of = Arc::clone(&self);
        let _ = std::thread::Builder::new().name("sound's guard".into()).spawn(move || loop {
            std::thread::sleep(Duration::from_secs(1));
            objc2::rc::autoreleasepool(|_| {
                of.guards_radio();
                of.rests();
            });
        });
        self.guards_ear();
    }

    /// Where the PC's sound broke off it is fetched once more, a few times.
    fn guards_radio(self: &Arc<Self>) {
        let came = (!self.over.load(Ordering::Acquire)).then(|| self.came.load(Ordering::Acquire) as f64 / 1000.0);
        let does = self.radio().looks(came, self.now());
        match does {
            Does::Nothing => {}
            Does::Anew => self.fetches(),
            Does::GivesUp => {
                self.fetches();
                if let Some(hub) = self.hub.get() {
                    hub.notes("The sound broke off.");
                }
            }
        }
    }

    /// His last word is over, nothing else sounds and nobody is heard: the phone may rest, and whoever played before may go on. (An engine
    /// that runs keeps the app awake behind other apps. J.A.I. inside the app has timers that ring only while he is awake: there it goes
    /// on. What is paused on the lock screen keeps its place there, and a call gives back what it took by itself.)
    fn rests(&self) {
        let inside = self.hub.get().is_none_or(|hub| hub.inside());
        if self.lock().is_none() {
            return;
        }
        let _ = self.with(|engine| {
            // (Asked in here: whoever wants a sound says so before he gets the engine.)
            let (plays, waits) = { let radio = self.radio(); (radio.plays(), radio.waits()) };
            // SAFETY: as above, and the one session of this app.
            let runs = unsafe { engine.engine.isRunning() };
            if plays || runs && inside || self.mic.load(Ordering::Acquire) || self.ringing.load(Ordering::Acquire) || self.now() < self.says.load(Ordering::Acquire) + 5000 {
                return Ok(());
            }
            unsafe {
                if runs {
                    engine.engine.stop();
                }
                if !waits && HAS_IT.swap(false, Ordering::AcqRel) {
                    let _ = AVAudioSession::sharedInstance().setActive_withOptions_error(false, AVAudioSessionSetActiveOptions::NotifyOthersOnDeactivation);
                }
            }
            Ok(())
        });
    }

    fn radio(&self) -> MutexGuard<'_, Radio> {
        self.radio.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The phone's sound is for this app alone: only then the PC's song stands on the lock screen. (Paused there it keeps that place, until
    /// another app plays.)
    fn alone(&self) -> bool {
        let (plays, wanted) = { let radio = self.radio(); (radio.plays(), radio.wanted()) };
        plays || wanted && !others_play()
    }

    /// Looks every second whether the microphone still gives something; where it doesn't, he opens it again, and says so where
    /// he can't.
    fn guards_ear(self: Arc<Self>) {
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
                // (The phone forgot how its sound was set up, too.)
                if of.radio().plays() {
                    of.fetches();
                }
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
            // (A call or Siri takes the PC's sound away, and the phone says whether it may come back. Headphones that are pulled out pause it.)
            for (name, call) in [(AVAudioSessionInterruptionNotification, true), (AVAudioSessionRouteChangeNotification, false)] {
                let of = Arc::downgrade(self);
                let block = RcBlock::new(move |note: NonNull<NSNotification>| {
                    let Some(of) = of.upgrade() else { return };
                    let note = note.as_ref();
                    if !call {
                        if number(note, AVAudioSessionRouteChangeReasonKey) == AVAudioSessionRouteChangeReason::OldDeviceUnavailable.0 && of.radio().is_unplugged() {
                            of.fetches();
                        }
                        return;
                    }
                    let begins = number(note, AVAudioSessionInterruptionTypeKey) == AVAudioSessionInterruptionType::Began.0;
                    of.taken(begins, number(note, AVAudioSessionInterruptionOptionKey) & 1 == 1);
                });
                if let Some(name) = name {
                    std::mem::forget(NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(name), None, None, &block));
                }
            }
        }
    }

    /// The phone takes the sound, or gives it back (`goes_on`: what played before may go on). The switch shows what one hears.
    fn taken(self: &Arc<Self>, begins: bool, goes_on: bool) {
        let follows = if begins { self.radio().is_taken(wall()) } else { self.radio().given_back(goes_on, wall()) };
        if follows {
            self.fetches();
        }
    }

    /// Plays this after what he is saying already.
    pub fn speak(&self, sound: &[i16], rate: u32) -> Result<(), String> {
        let from = self.says.load(Ordering::Acquire).max(self.now());
        self.says.store(from + sound.len() as u64 * 1000 / u64::from(rate.max(1)), Ordering::Release);
        self.with(|engine| {
            // SAFETY: as above.
            if !self.mic.load(Ordering::Acquire) && !unsafe { engine.engine.isRunning() } {
                session(false, self.alone())?;
            }
            engine.plays(sound, rate, false)
        })
    }

    /// Takes the phone's sound for a moment from whatever plays, which falls silent by that.
    pub fn silences(&self) -> bool {
        let mic = self.mic.load(Ordering::Acquire);
        let took = session(mic, true).is_ok();
        std::thread::sleep(Duration::from_millis(400));
        let _ = session(mic, self.alone());
        // (And nobody is told later that it may go on.)
        HAS_IT.store(false, Ordering::Release);
        took
    }

    /// What the PC plays is wanted here (it may be paused).
    pub fn is_radio(&self) -> bool {
        self.radio().wanted()
    }

    pub fn hush(&self) {
        self.ringing.store(false, Ordering::Release);
        self.says.store(self.now(), Ordering::Release);
        // (Nothing has sounded yet: no engine is made for silence.)
        if self.lock().is_none() {
            return;
        }
        let _ = self.with(|engine| {
            // SAFETY: a node of this engine: it lets go of everything that waits.
            unsafe { engine.voice.node.stop() };
            Ok(())
        });
    }

    /// What the PC plays is to sound here, or no longer.
    pub fn listens(self: &Arc<Self>, on: bool) {
        self.radio().wants(on);
        self.fetches();
    }

    /// Sir pauses it on the lock screen, or goes on (None: the other way than it stands there). Whether it is paused then.
    pub fn holds(self: &Arc<Self>, is: Option<bool>) -> bool {
        let (paused, follows) = self.radio().holds(is, wall());
        if follows {
            self.fetches();
        }
        paused
    }

    /// What the PC says of its song (None: it knows of none). Whether it stands on the lock screen as playing.
    pub fn song(self: &Arc<Self>, plays: Option<bool>) -> bool {
        let others = others_play();
        let (follows, goes) = { let mut radio = self.radio(); (radio.tells(plays, others, wall()), radio.goes()) };
        if follows {
            self.fetches();
        }
        goes
    }

    /// The PC's sound from now on, or no longer, as it is wanted at this very moment (the switch shows it): on a thread of its own, which
    /// ends with it.
    fn fetches(self: &Arc<Self>) {
        let of = Arc::clone(self);
        let _ = std::thread::Builder::new().name("the PC's sound".into()).spawn(move || {
            let turn = of.turn.fetch_add(1, Ordering::AcqRel) + 1;
            of.came.store(0, Ordering::Release);
            of.over.store(false, Ordering::Release);
            let _ = of.with(|engine| {
                // SAFETY: a node of this engine: it lets go of everything that waits.
                unsafe { engine.radio.node.stop() };
                engine.store = Store::default();
                // (Alone, where he need not listen beside it: then it stands on the lock screen, with its keys.)
                if of.radio().plays() && !of.mic.load(Ordering::Acquire) {
                    let _ = session(false, true);
                }
                Ok(())
            });
            let plays = of.radio().plays();
            if let Some(hub) = of.hub.get() {
                hub.radio_is(of.radio().wanted());
            }
            if plays {
                of.hears_the_pc(turn);
            }
        });
    }

    /// What the PC plays, as it comes, until that ends or is no longer wanted.
    fn hears_the_pc(&self, turn: u32) {
        let mine = || self.turn.load(Ordering::Acquire) == turn;
        if let (Some(parts), Some(mut mp3)) = (crate::app::PARTS.get(), Mp3::new()) {
            let _ = parts.places.stream("GET", "/api/sound.mp3", None, Duration::from_secs(25), |piece| {
                objc2::rc::autoreleasepool(|_| mp3.takes(piece, |rate, sound| self.lays(turn, rate, sound)));
                mine()
            }, |_| {});
        }
        if mine() {
            self.over.store(true, Ordering::Release);
        }
    }

    /// The next of it, left and right in turn.
    fn lays(&self, turn: u32, rate: u32, sound: &[f32]) {
        let count = sound.len() / 2;
        let _ = self.with(|engine| {
            // (Asked in here: whoever switches it off says so before he gets the engine.)
            if self.turn.load(Ordering::Acquire) != turn {
                return Ok(());
            }
            let form = Engine::leads(&engine.engine, &mut engine.radio, rate).ok_or("no such sound")?;
            engine.start()?;
            // (Only what can be heard has come: where a call has the sound, it is fetched anew later.)
            self.came.fetch_add(count as u64 * 1000 / u64::from(rate), Ordering::AcqRel);
            // SAFETY: readings of a node of this engine, which has no time before it plays.
            let at = unsafe { engine.radio.node.lastRenderTime().and_then(|now| engine.radio.node.playerTimeForNodeTime(&now)).map_or(0, |at| at.sampleTime()) };
            let Some(still) = engine.store.takes(at, count as i64, i64::from(rate)) else { return Ok(()) };
            if still > 0 {
                Engine::put(&engine.radio, &form, still as usize, false, |_, _| 0.0)?;
            }
            Engine::put(&engine.radio, &form, count, false, |side, n| sound[2 * n + side])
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
                            let _ = session(false, of.alone());
                        }
                        let form = Engine::leads(&engine.engine, &mut engine.inner, cpal::RATE).ok_or("no such sound")?;
                        engine.start()?;
                        Engine::put(&engine.inner, &form, PIECE, false, |_, n| (both[2 * n] + both[2 * n + 1]) / 2.0)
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
                // (Beside another app's music where the phone's sound is not given back afterwards.)
                session(false, !(self.radio().waits() && others_play()))?;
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
