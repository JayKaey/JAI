//! Sound on the phone through AVFoundation: the microphone only while listening (an engine tap at
//! the hardware rate, down to 16 kHz mono i16 in Rust), and the PC's WAV through AVAudioPlayer.
//! The audio session is `playAndRecord`, so a session started in the foreground survives the lock
//! screen (UIBackgroundModes audio).

use crate::pcm::{rms, Resampler, Vad, VadEvent, FRAME, MAX_SAMPLES};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_avf_audio::{
    AVAudioEngine, AVAudioPCMBuffer, AVAudioPlayer, AVAudioSession, AVAudioSessionCategoryOptions, AVAudioSessionCategoryPlayAndRecord,
    AVAudioSessionModeDefault, AVAudioTime,
};
use objc2_foundation::NSData;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};

pub enum Ev {
    /// Loudness 0..1 of the last buffer.
    Level(f32),
    /// The utterance ended (hands-free).
    End,
    /// Nobody spoke for a long while (hands-free): stop listening.
    Silent,
}

pub fn activate() -> Result<(), String> {
    unsafe {
        let s = AVAudioSession::sharedInstance();
        s.setCategory_mode_options_error(
            AVAudioSessionCategoryPlayAndRecord.ok_or("no category")?,
            AVAudioSessionModeDefault.ok_or("no mode")?,
            AVAudioSessionCategoryOptions::DefaultToSpeaker | AVAudioSessionCategoryOptions::AllowBluetooth | AVAudioSessionCategoryOptions::AllowBluetoothA2DP,
        )
        .map_err(|e| e.localizedDescription().to_string())?;
        s.setActive_error(true).map_err(|e| e.localizedDescription().to_string())
    }
}

struct Inner {
    rs: Resampler,
    buf: Vec<i16>,
    pend: Vec<i16>,
    vad: Vad,
    hands_free: bool,
    speech_from: Option<usize>,
    frames: u32,
    done: bool,
    cb: Box<dyn Fn(Ev) + Send>,
}

impl Inner {
    fn feed(&mut self, input: &[f32]) {
        let Inner { rs, buf, pend, vad, hands_free, speech_from, frames, done, cb } = self;
        let mut level = 0.0f32;
        rs.push(input, |s| {
            if buf.len() < MAX_SAMPLES {
                buf.push(s);
            }
            pend.push(s);
            if pend.len() == FRAME {
                let l = rms(pend);
                level = level.max(l);
                pend.clear();
                *frames += 1;
                if *hands_free && !*done {
                    match vad.frame(l) {
                        VadEvent::SpeechStart => *speech_from = Some(buf.len().saturating_sub(FRAME * 3)),
                        VadEvent::SpeechEnd => {
                            *done = true;
                            cb(Ev::End);
                        }
                        VadEvent::None => {}
                    }
                    // 15 s of nothing at all: give the microphone back.
                    if speech_from.is_none() && *frames == 750 {
                        *done = true;
                        cb(Ev::Silent);
                    }
                }
            }
        });
        // A speech-level scale for the rings: quiet rooms stay near 0, speech reaches 1.
        cb(Ev::Level((level * 6.0).min(1.0)));
    }
}

pub struct Mic {
    engine: Retained<AVAudioEngine>,
    inner: Arc<Mutex<Inner>>,
}

impl Mic {
    pub fn start(hands_free: bool, cb: impl Fn(Ev) + Send + 'static) -> Result<Mic, String> {
        activate()?;
        unsafe {
            let engine = AVAudioEngine::new();
            let input = engine.inputNode();
            let fmt = input.outputFormatForBus(0);
            let rate = fmt.sampleRate();
            if rate < 8000.0 || fmt.channelCount() == 0 {
                return Err("The microphone is not available.".into());
            }
            let inner = Arc::new(Mutex::new(Inner {
                rs: Resampler::new(rate),
                buf: Vec::with_capacity(MAX_SAMPLES),
                pend: Vec::with_capacity(FRAME),
                vad: Vad::new(),
                hands_free,
                speech_from: None,
                frames: 0,
                done: false,
                cb: Box::new(cb),
            }));
            let tap_inner = inner.clone();
            let block = RcBlock::new(move |buf: NonNull<AVAudioPCMBuffer>, _t: NonNull<AVAudioTime>| {
                let b = buf.as_ref();
                let n = b.frameLength() as usize;
                let ch = b.floatChannelData();
                if ch.is_null() || n == 0 {
                    return;
                }
                let samples = std::slice::from_raw_parts((*ch).as_ptr(), n);
                if let Ok(mut i) = tap_inner.try_lock() {
                    i.feed(samples);
                }
            });
            input.installTapOnBus_bufferSize_format_block(0, 2048, Some(&fmt), RcBlock::as_ptr(&block));
            engine.prepare();
            engine.startAndReturnError().map_err(|e| e.localizedDescription().to_string())?;
            Ok(Mic { engine, inner })
        }
    }

    /// A tap turns a held key into a hands-free sentence: from now on the voice detector ends it.
    pub fn set_hands_free(&self, on: bool) {
        if let Ok(mut i) = self.inner.lock() {
            i.hands_free = on;
        }
    }

    /// Stops listening; what was heard, with the quiet before the first word cut off in hands-free.
    pub fn stop(self) -> Vec<i16> {
        unsafe {
            self.engine.inputNode().removeTapOnBus(0);
            self.engine.stop();
        }
        let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let from = i.speech_from.unwrap_or(0);
        let mut v = std::mem::take(&mut i.buf);
        v.drain(..from.min(v.len()));
        v
    }
}

pub fn play(wav: &[u8]) -> Result<Retained<AVAudioPlayer>, String> {
    activate()?;
    unsafe {
        let p = AVAudioPlayer::initWithData_error(AVAudioPlayer::alloc(), &NSData::with_bytes(wav)).map_err(|e| e.localizedDescription().to_string())?;
        p.setMeteringEnabled(true);
        p.prepareToPlay();
        if !p.play() {
            return Err("The sound could not start.".into());
        }
        Ok(p)
    }
}

/// The voice's loudness 0..1 now.
pub fn voice_level(p: &AVAudioPlayer) -> f32 {
    unsafe {
        p.updateMeters();
        ((p.averagePowerForChannel(0) + 45.0) / 45.0).clamp(0.0, 1.0)
    }
}
