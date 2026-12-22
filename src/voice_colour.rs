//! OpenVoice V2 (MyShell, MIT) tone transfer for eSpeak's multilingual
//! pronunciation, accented voices and any clause the English model declines.
use super::{dsp, session, Result, KOKORO_RATE};
use crate::fish_zero_shot_tts as fish;
use ort::{session::Session, value::Tensor};
use std::path::Path;

const RATE: u32 = 22_050;
const FFT: usize = 1024;
const BINS: usize = FFT / 2 + 1;
const HOP: usize = 256;

// Periodic Hann, using the same reflection and centring as the native converter.
fn spectrogram(pcm: &[f32]) -> Result<Vec<f32>> {
    if pcm.len() < KOKORO_RATE as usize / 12 || pcm.len() > KOKORO_RATE as usize * 25 || !pcm.iter().all(|v| v.is_finite()) {
        return Err("invalid length or sample".into());
    }
    let mut x = dsp::resample(pcm, KOKORO_RATE, RATE);
    let frames = x.len().div_ceil(HOP);
    x.resize(frames * HOP, 0.);
    let win: [f32; FFT] = std::array::from_fn(|i| 0.5 - 0.5 * (i as f32 * std::f32::consts::TAU / FFT as f32).cos());
    let mut spec = Vec::with_capacity(frames * BINS);
    for f in 0..frames {
        let mut re = [0.; FFT];
        let mut im = [0.; FFT];
        for i in 0..FFT {
            let j = (f * HOP + i).abs_diff((FFT - HOP) / 2);
            re[i] = x[if j >= x.len() { 2 * x.len() - 2 - j } else { j }] * win[i];
        }
        fish::fft(&mut re, &mut im, false);
        spec.extend((0..BINS).map(|i| (re[i] * re[i] + im[i] * im[i] + 1e-6).sqrt()));
    }
    Ok(spec)
}

fn encode(net: &mut Session, spec: &[f32]) -> Result<Vec<f32>> {
    let t = spec.len() / BINS;
    let input = Tensor::from_array(([1usize, t, BINS], spec.to_vec()))?;
    let out = net.run(ort::inputs!["spec"=>input])?;
    let v = out[0].try_extract_tensor::<f32>()?.1;
    if v.len() != 256 || !v.iter().all(|v| v.is_finite()) {
        return Err("bad colour vector".into());
    }
    Ok(v.to_vec())
}

fn noise(n: usize) -> Vec<f32> {
    let mut seed = 0x9e3779b9_u32;
    let mut uniform = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (1 + (seed >> 8)) as f32 / 16_777_216.
    };
    let mut result = Vec::with_capacity(n);
    for _ in 0..n / 2 {
        let r = (-2. * uniform().ln()).sqrt();
        let (s, c) = (std::f32::consts::TAU * uniform()).sin_cos();
        result.extend([r * s, r * c]);
    }
    result
}

fn encoder(dir: &Path) -> Result<Session> {
    session(&dir.join("fp16/ref_encoder.onnx"), 2)
}
pub(super) fn reference(dir: &Path, clips: &[Vec<f32>]) -> Result<Vec<f32>> {
    let mut net = encoder(dir)?;
    let mut tone = vec![0.; 256];
    for clip in clips {
        let v = encode(&mut net, &spectrogram(clip)?)?;
        for (sum, x) in tone.iter_mut().zip(v) {
            *sum += x / clips.len() as f32;
        }
    }
    Ok(tone)
}

pub(super) struct Converter {
    encoder: Session,
    model: Session,
}

impl Converter {
    pub(super) fn open(dir: &Path, threads: usize) -> Result<Self> {
        Ok(Self { encoder: encoder(dir)?, model: session(&dir.join("fp16/converter.onnx"), threads)? })
    }

    pub(super) fn convert(&mut self, source: &[f32], target: &[f32]) -> Result<Vec<f32>> {
        let spec = spectrogram(source)?;
        let t = spec.len() / BINS;
        let origin = encode(&mut self.encoder, &spec)?;
        let mut bins = vec![0.; spec.len()];
        for (i, col) in spec.chunks_exact(BINS).enumerate() {
            for j in 0..BINS {
                bins[j * t + i] = col[j];
            }
        }
        let out = self.model.run(ort::inputs![
            "spec"=>Tensor::from_array(([1usize,BINS,t],bins))?,
            "noise"=>Tensor::from_array(([1usize,192,t],noise(192*t)))?,
            "src_se"=>Tensor::from_array(([1usize,256,1],origin))?,
            "tgt_se"=>Tensor::from_array(([1usize,256,1],target.to_vec()))?
        ])?;
        let wave = out[0].try_extract_tensor::<f32>()?.1;
        if wave.len() != t * HOP || !wave.iter().all(|x| x.is_finite()) || dsp::rms(wave) < 0.001 {
            return Err("invalid transfer".into());
        }
        let mut result = dsp::resample(wave, RATE, KOKORO_RATE);
        result.resize(source.len(), 0.);
        gate(&mut result, source);
        Ok(result)
    }
}

/// Follow the original speech envelope through pauses. Leave 20 ms on
/// both sides of consonants before fading out the model's noise floor.
fn gate(audio: &mut [f32], original: &[f32]) {
    const STEP: usize = 240;
    let levels: Vec<_> = original.chunks(STEP).map(dsp::rms).collect();
    let mut gain = 0.;
    for (i, frame) in audio.chunks_mut(STEP).enumerate() {
        let level = levels[i.saturating_sub(2)..(i + 3).min(levels.len())].iter().copied().fold(0., f32::max);
        let target = ((level - 0.00006) / 0.0006).clamp(0., 1.);
        for (j, a) in frame.iter_mut().enumerate() {
            *a *= gain + (target - gain) * (j as f32 / STEP as f32);
        }
        gain = target;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_voice_spectrum_is_linear_time_major_and_reflects_edges() {
        let tone: Vec<_> = (0..24000).map(|i| (std::f32::consts::TAU * RATE as f32 * 32.0 * i as f32 / (FFT * 24000) as f32).cos() * 0.1).collect();
        let spec = spectrogram(&tone).unwrap();
        assert_eq!(spec.len(), (RATE as usize).div_ceil(HOP) * BINS);
        for f in [0, 5, 21] {
            let frame = &spec[f * BINS..][..BINS];
            assert_eq!(frame.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0, 32);
            assert!((frame[32] - 25.6).abs() < 2.0);
        }
        assert!(spectrogram(&tone[..100]).is_err());
        assert!(spectrogram(&[f32::NAN; 4000]).is_err());
        assert_eq!(noise(1024), noise(1024));
    }

    #[test]
    fn private_voice_fades_in_the_gaps_and_keeps_quiet_consonants() {
        let mut original = vec![0.; 4800];
        original[2400..2640].fill(0.013);
        let mut output = vec![0.05; 4800];
        gate(&mut output, &original);
        assert!(output[..1800].iter().chain(&output[3400..]).all(|s| *s == 0.));
        assert!(output[2200..3100].iter().all(|s| *s == 0.05));
    }
}
