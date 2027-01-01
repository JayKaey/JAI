//! What J.A.I. plays, for the iPhone app: the part of `cpal` he uses, with one loudspeaker and no microphone (the app's ear
//! hears). The app's sound engine takes what is played from `mix`.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

pub use dasp_sample::{FromSample, Sample};

/// Samples a second of the loudspeaker; it has two channels.
pub const RATE: u32 = 48_000;

type Voice = (AtomicBool, Mutex<Box<dyn FnMut(&mut [f32]) + Send>>);

static VOICES: Mutex<Vec<Weak<Voice>>> = Mutex::new(Vec::new());

fn lock<T: ?Sized>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether anything of his plays now.
pub fn sounds() -> bool {
    lock(&VOICES).iter().filter_map(Weak::upgrade).any(|voice| voice.0.load(Ordering::Acquire))
}

/// Puts all that plays into `out` (two channels, left first).
pub fn mix(out: &mut [f32]) {
    out.fill(0.0);
    let voices: Vec<Arc<Voice>> = {
        let mut all = lock(&VOICES);
        all.retain(|voice| voice.strong_count() > 0);
        all.iter().filter_map(Weak::upgrade).collect()
    };
    let mut one = vec![0.0; out.len()];
    for voice in voices.iter().filter(|voice| voice.0.load(Ordering::Acquire)) {
        one.fill(0.0);
        lock(&voice.1)(&mut one);
        out.iter_mut().zip(&one).for_each(|(all, one)| *all = (*all + one).clamp(-1.0, 1.0));
    }
}

pub struct Host;
pub struct Device;
pub struct Stream(Arc<Voice>);
pub struct InputCallbackInfo;
pub struct OutputCallbackInfo;

pub fn default_host() -> Host {
    Host
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleRate(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferSize {
    Default,
    Fixed(u32),
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleFormat {
    I16,
    I32,
    U8,
    U16,
    F32,
    F64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamConfig {
    pub channels: u16,
    pub sample_rate: SampleRate,
    pub buffer_size: BufferSize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupportedStreamConfig;

impl SupportedStreamConfig {
    pub fn channels(&self) -> u16 {
        2
    }
    pub fn sample_rate(&self) -> SampleRate {
        SampleRate(RATE)
    }
    pub fn sample_format(&self) -> SampleFormat {
        SampleFormat::F32
    }
    pub fn config(&self) -> StreamConfig {
        StreamConfig { channels: 2, sample_rate: SampleRate(RATE), buffer_size: BufferSize::Default }
    }
}

impl From<SupportedStreamConfig> for StreamConfig {
    fn from(of: SupportedStreamConfig) -> Self {
        of.config()
    }
}

/// There is no such device.
#[derive(Clone, Debug)]
pub struct Missing;
pub type BuildStreamError = Missing;
pub type StreamError = Missing;

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("the app itself hears")
    }
}

impl std::error::Error for Missing {}

pub trait SizedSample: Sample {
    const FORMAT: SampleFormat;
    fn loud(self) -> f32;
}

macro_rules! sized {
    ($($of:ty: $format:ident),*) => { $(impl SizedSample for $of {
        const FORMAT: SampleFormat = SampleFormat::$format;
        fn loud(self) -> f32 {
            f32::from_sample(self)
        }
    })* };
}
sized!(i16: I16, i32: I32, u8: U8, u16: U16, f32: F32, f64: F64);

pub mod traits {
    use super::*;

    pub trait HostTrait {
        fn input_devices(&self) -> Result<std::iter::Empty<Device>, Missing> {
            Ok(std::iter::empty())
        }
        fn output_devices(&self) -> Result<std::iter::Once<Device>, Missing> {
            Ok(std::iter::once(Device))
        }
        fn default_input_device(&self) -> Option<Device> {
            None
        }
        fn default_output_device(&self) -> Option<Device> {
            Some(Device)
        }
    }

    impl HostTrait for Host {}

    pub trait DeviceTrait {
        fn name(&self) -> Result<String, Missing> {
            Ok("the phone".into())
        }
        fn default_input_config(&self) -> Result<SupportedStreamConfig, Missing> {
            Err(Missing)
        }
        fn default_output_config(&self) -> Result<SupportedStreamConfig, Missing> {
            Ok(SupportedStreamConfig)
        }
        fn build_input_stream<T: SizedSample, D, E>(&self, _: &StreamConfig, _: D, _: E, _: Option<Duration>) -> Result<Stream, Missing>
        where
            D: FnMut(&[T], &InputCallbackInfo) + Send + 'static,
            E: FnMut(StreamError) + Send + 'static,
        {
            Err(Missing)
        }
        fn build_output_stream<T: SizedSample + Send + 'static, D, E>(&self, _: &StreamConfig, mut data: D, _: E, _: Option<Duration>) -> Result<Stream, Missing>
        where
            D: FnMut(&mut [T], &OutputCallbackInfo) + Send + 'static,
            E: FnMut(StreamError) + Send + 'static,
        {
            let mut piece = Vec::new();
            let voice: Arc<Voice> = Arc::new((
                AtomicBool::new(false),
                Mutex::new(Box::new(move |out: &mut [f32]| {
                    piece.clear();
                    piece.resize(out.len(), T::EQUILIBRIUM);
                    data(&mut piece, &OutputCallbackInfo);
                    out.iter_mut().zip(&piece).for_each(|(out, sample)| *out = sample.loud());
                })),
            ));
            lock(&VOICES).push(Arc::downgrade(&voice));
            Ok(Stream(voice))
        }
    }

    impl DeviceTrait for Device {}

    pub trait StreamTrait {
        fn play(&self) -> Result<(), Missing>;
        fn pause(&self) -> Result<(), Missing>;
    }

    impl StreamTrait for Stream {
        fn play(&self) -> Result<(), Missing> {
            self.0 .0.store(true, Ordering::Release);
            Ok(())
        }
        fn pause(&self) -> Result<(), Missing> {
            self.0 .0.store(false, Ordering::Release);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::traits::{DeviceTrait, HostTrait, StreamTrait};
    use super::*;

    #[test]
    fn what_plays_is_mixed_and_what_rests_is_not() {
        let device = default_host().default_output_device().unwrap();
        let config = device.default_output_config().unwrap().config();
        let loud = device.build_output_stream(&config, |out: &mut [f32], _| out.fill(0.25), |_| (), None).unwrap();
        let other = device.build_output_stream(&config, |out: &mut [i16], _| out.fill(16_384), |_| (), None).unwrap();
        let mut out = [1.0; 8];
        mix(&mut out);
        assert!(out == [0.0; 8] && !sounds(), "nothing plays before it is told to");
        loud.play().unwrap();
        other.play().unwrap();
        mix(&mut out);
        assert!(out == [0.75; 8] && sounds());
        other.pause().unwrap();
        mix(&mut out);
        assert_eq!(out, [0.25; 8]);
        drop((loud, other));
        mix(&mut out);
        assert!(out == [0.0; 8] && !sounds());
    }
}
