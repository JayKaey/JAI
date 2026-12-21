//! Kokoro v1's CPU decoder normalises a channel, applies the speaker's style and
//! the Snake activation. Keep that row hot instead of writing a full tensor after
//! every operation. Use the model's own coefficients and ONNX Runtime's workers.

use ort::operator::{BoxedKernel, ComputeContext, KernelContext, Operator, OperatorDomain, OperatorInput, OperatorOutput};
use ort::value::TensorElementType::Float32;
use ring::digest::{digest, SHA256};

/// Only this graph uses the axes, epsilon and square below. Any other export
/// takes the ordinary three-stage path, as does a runtime without custom ops.
pub fn decoder(model: &[u8], feed: &[(&str, u64)]) -> Option<Vec<u8>> {
    let recipe = crate::onnx_cut::recipe(model)?;
    let signature = digest(&SHA256, &recipe).as_ref().iter().map(|b| format!("{b:02x}")).collect::<String>();
    if signature != "a83ca4e0a45f1974e2a72cafa10ce64b76a1e664289139a6e66507cba35c7318" {
        return None;
    }
    crate::onnx_cut::voice_decoder(model, feed)
}

pub fn domain() -> ort::Result<OperatorDomain> {
    OperatorDomain::new("jai")?.add(VoiceBlock)
}

// Independent partial sums vectorise without relying on a particular instruction set.
fn mean(row: &[f32], value: impl Fn(f32) -> f32) -> f32 {
    let mut sums = [0.0; 16];
    let (blocks, tail) = row.as_chunks::<16>();
    for block in blocks {
        for (sum, &x) in sums.iter_mut().zip(block) {
            *sum += value(x);
        }
    }
    (sums.iter().sum::<f32>() + tail.iter().copied().map(value).sum::<f32>()) / row.len() as f32
}

fn channel(out: &mut [f32], row: &[f32], scale: f32, bias: f32, alpha: f32, inverse: f32) {
    let centre = mean(row, |x| x);
    let deviation = (mean(row, |x| (x - centre) * (x - centre)) + 1e-5).sqrt();
    for (sample, &x) in out.iter_mut().zip(row) {
        let styled = (x - centre) / deviation * scale + bias;
        let wave = (styled * alpha).sin();
        *sample = styled + inverse * (wave * wave);
    }
}

struct VoiceBlock;

impl Operator for VoiceBlock {
    type Kernel<'a> = BoxedKernel<'a>;

    fn name(&self) -> &str {
        "VoiceBlock"
    }

    fn inputs(&self) -> impl IntoIterator<Item = OperatorInput> {
        (0..5).map(|_| OperatorInput::required(Float32))
    }

    fn outputs(&self) -> impl IntoIterator<Item = OperatorOutput> {
        [OperatorOutput::required(Float32)]
    }

    fn create_kernel<'a>(&self, _: &KernelContext<'a>) -> ort::Result<Self::Kernel<'a>> {
        Ok(Box::new(|ctx: &ComputeContext| {
            let input = |i| ctx.input(i)?.ok_or_else(|| ort::Error::new("Missing voice input"));
            let (x, a, b, h, r) = (input(0)?, input(1)?, input(2)?, input(3)?, input(4)?);
            let (shape, x) = x.try_extract_tensor::<f32>()?;
            let scale = a.try_extract_tensor::<f32>()?.1;
            let bias = b.try_extract_tensor::<f32>()?.1;
            let alpha = h.try_extract_tensor::<f32>()?.1;
            let inverse = r.try_extract_tensor::<f32>()?.1;
            let channels = scale.len();
            if shape.len() != 3 || shape[0] != 1 || channels == 0 || shape[1] != channels as i64 || x.is_empty() || [bias, alpha, inverse].iter().any(|k| k.len() != channels) {
                return Err(ort::Error::new("Unexpected voice channel dimensions"));
            }
            let mut out = ctx.output(0, shape.to_vec())?.ok_or_else(|| ort::Error::new("Missing voice output"))?;
            let samples = out.try_extract_tensor_mut::<f32>()?.1;
            let width = x.len() / channels;
            // par_for shares a closure. Each job takes just its own disjoint row.
            let rows: Vec<_> = samples.chunks_exact_mut(width).map(std::sync::Mutex::new).collect();
            ctx.par_for(channels, 0, |i| {
                let mut row = rows[i].lock().unwrap_or_else(|e| e.into_inner());
                channel(&mut row, &x[i * width..(i + 1) * width], scale[i], bias[i], alpha[i], inverse[i]);
            })
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_block_matches_the_separate_operations_for_short_long_and_silent_channels() {
        for len in [1, 15, 16, 17, 128, 24_121] {
            let signal: Vec<f32> = (0..len).map(|i| (i as f32 * 0.02).sin() - 0.1).collect();
            for row in [signal, vec![0.25; len], vec![0.0; len]] {
                let mut out = vec![0.0; len];
                channel(&mut out, &row, 1.5, -0.75, 0.8, 1.25);
                let m = row.iter().map(|&x| x as f64).sum::<f64>() / len as f64;
                let v = row.iter().map(|&x| (x as f64 - m).powi(2)).sum::<f64>() / len as f64;
                for (&y, &x) in out.iter().zip(&row) {
                    let a = (x as f64 - m) / (v + 1e-5).sqrt() * 1.5 - 0.75;
                    let expected = a + (a * 0.8).sin().powi(2) * 1.25;
                    assert!((y as f64 - expected).abs() < 0.00005, "{len}: {y} vs {expected}");
                }
            }
        }
        assert!(decoder(&[], &[]).is_none());
    }
}
