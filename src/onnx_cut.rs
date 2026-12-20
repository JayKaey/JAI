//! An ONNX model cut at named tensors, in memory: a part of the graph whose inputs are the cut
//! tensors (and the model's own inputs it still reads) and whose outputs are the tensors asked
//! for. Kokoro's one graph becomes three this way (`tts::Kokoro`): text to timing, timing to
//! pitch and energy, and all of it to sound, so `prosody` can edit what passes between them.
//!
//! Protobuf by hand: nodes and weights are copied as bytes, and only names are decoded.

use std::collections::{HashMap, HashSet};

/// ONNX's element types of the tensors Kokoro is cut at.
pub const F32: u64 = 1;
pub const I64: u64 = 7;

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let (mut v, mut s) = (0u64, 0);
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        v |= u64::from(c & 0x7F) << s;
        if c < 0x80 {
            return Some(v);
        }
        s += 7;
        if s > 63 {
            return None;
        }
    }
}

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn put_bytes(out: &mut Vec<u8>, field: u64, payload: &[u8]) {
    put_varint(out, field << 3 | 2);
    put_varint(out, payload.len() as u64);
    out.extend_from_slice(payload);
}

type Span = (usize, usize);

/// A message's fields: (number, payload, the whole field with its key). None if it is no protobuf.
fn fields(b: &[u8], (start, end): Span) -> Option<Vec<(u64, Span, Span)>> {
    let (mut i, mut out) = (start, Vec::new());
    while i < end {
        let whole = i;
        let key = varint(b, &mut i)?;
        let payload = match key & 7 {
            0 => {
                let s = i;
                varint(b, &mut i)?;
                (s, i)
            }
            2 => {
                let n = varint(b, &mut i)? as usize;
                i = i.checked_add(n)?;
                (i - n, i)
            }
            5 => {
                i += 4;
                (i - 4, i)
            }
            1 => {
                i += 8;
                (i - 8, i)
            }
            _ => return None,
        };
        if i > end {
            return None;
        }
        out.push((key >> 3, payload, (whole, i)));
    }
    Some(out)
}

fn text(b: &[u8], (start, end): Span) -> String {
    String::from_utf8_lossy(&b[start..end]).into_owned()
}

/// The string in `field` of the message at `at`.
fn name(b: &[u8], at: Span, field: u64) -> Option<String> {
    Some(fields(b, at)?.into_iter().find(|f| f.0 == field).map(|f| text(b, f.1)).unwrap_or_default())
}

/// `ValueInfoProto { name, type { tensor_type { elem_type } } }`, its shape left open.
fn value_info(name: &str, elem: u64) -> Vec<u8> {
    let mut tensor = Vec::new();
    put_varint(&mut tensor, 1 << 3);
    put_varint(&mut tensor, elem);
    let mut kind = Vec::new();
    put_bytes(&mut kind, 1, &tensor);
    let mut info = Vec::new();
    put_bytes(&mut info, 1, name.as_bytes());
    put_bytes(&mut info, 2, &kind);
    info
}

/// The part of `model` that computes `want` from `feed` (name, element type): the nodes between
/// them, the weights those read and the model's own inputs they still need. None when the model
/// is no ONNX file or one of the names is not a tensor of its graph (another export of it).
pub fn cut(model: &[u8], feed: &[(&str, u64)], want: &[(&str, u64)]) -> Option<Vec<u8>> {
    let top = fields(model, (0, model.len()))?;
    let graph = top.iter().find(|f| f.0 == 7)?.1;
    let parts = fields(model, graph)?;
    let mut producer: HashMap<String, usize> = HashMap::new();
    let mut nodes: Vec<(Vec<String>, Span)> = Vec::new();
    let mut weights: Vec<(String, Span)> = Vec::new();
    let mut inputs: Vec<(String, Span)> = Vec::new();
    for &(field, payload, whole) in &parts {
        match field {
            1 => {
                let mut reads = Vec::new();
                for (f, p, _) in fields(model, payload)? {
                    match f {
                        1 => reads.push(text(model, p)),
                        2 => {
                            producer.insert(text(model, p), nodes.len());
                        }
                        _ => {}
                    }
                }
                nodes.push((reads, whole));
            }
            5 => weights.push((name(model, payload, 8)?, whole)),
            11 => inputs.push((name(model, payload, 1)?, whole)),
            _ => {}
        }
    }
    if feed.iter().chain(want).any(|(tensor, _)| !producer.contains_key(*tensor)) {
        return None;
    }
    let fed: HashSet<&str> = feed.iter().map(|f| f.0).collect();
    let mut keep = vec![false; nodes.len()];
    let mut used = HashSet::new();
    let mut stack: Vec<&str> = want.iter().map(|w| w.0).collect();
    while let Some(tensor) = stack.pop() {
        if tensor.is_empty() || !used.insert(tensor) || fed.contains(tensor) {
            continue;
        }
        if let Some(&n) = producer.get(tensor) {
            if !keep[n] {
                keep[n] = true;
                stack.extend(nodes[n].0.iter().map(String::as_str));
            }
        }
    }
    // Keep spans until the length is known. The weights go straight from the original
    // file into the final buffer. Intermediate shapes (13) don't apply to a cut.
    let mut spans: Vec<Span> = nodes.iter().zip(keep).filter_map(|(node, keep)| keep.then_some(node.1)).collect();
    spans.extend(parts.iter().filter(|p| !matches!(p.0, 1 | 5 | 11 | 12 | 13)).map(|p| p.2));
    spans.extend(weights.iter().chain(&inputs).filter(|(name, _)| used.contains(name.as_str())).map(|(_, at)| *at));
    let mut ends = Vec::new();
    for (tensor, elem) in feed.iter().filter(|(tensor, _)| used.contains(*tensor)) {
        put_bytes(&mut ends, 11, &value_info(tensor, *elem));
    }
    for (tensor, elem) in want {
        put_bytes(&mut ends, 12, &value_info(tensor, *elem));
    }
    let len = spans.iter().map(|(start, end)| end - start).sum::<usize>() + ends.len();
    let mut out = Vec::with_capacity(len + 1024);
    for &(_, _, whole) in top.iter().filter(|f| f.0 != 7) {
        out.extend_from_slice(&model[whole.0..whole.1]);
    }
    put_varint(&mut out, 7 << 3 | 2);
    put_varint(&mut out, len as u64);
    for (start, end) in spans {
        out.extend_from_slice(&model[start..end]);
    }
    out.extend(ends);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(reads: &[&str], makes: &str) -> Vec<u8> {
        let mut n = Vec::new();
        reads.iter().for_each(|r| put_bytes(&mut n, 1, r.as_bytes()));
        put_bytes(&mut n, 2, makes.as_bytes());
        put_bytes(&mut n, 4, b"Add");
        n
    }

    fn weight(name: &str) -> Vec<u8> {
        let mut w = Vec::new();
        put_bytes(&mut w, 8, name.as_bytes());
        put_bytes(&mut w, 9, &[0; 16]);
        w
    }

    /// in + w1 -> a; a + w2 -> b; b + w3 -> out.
    fn model() -> Vec<u8> {
        let mut g = Vec::new();
        for n in [node(&["in", "w1"], "a"), node(&["a", "w2"], "b"), node(&["b", "w3"], "out")] {
            put_bytes(&mut g, 1, &n);
        }
        put_bytes(&mut g, 2, b"three sums");
        ["w1", "w2", "w3"].iter().for_each(|w| put_bytes(&mut g, 5, &weight(w)));
        put_bytes(&mut g, 11, &value_info("in", F32));
        put_bytes(&mut g, 12, &value_info("out", F32));
        let mut m = Vec::new();
        put_varint(&mut m, 1 << 3);
        put_varint(&mut m, 9);
        put_bytes(&mut m, 7, &g);
        m
    }

    /// (nodes' outputs, weights, inputs, outputs) of a model.
    fn read(model: &[u8]) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
        let graph = fields(model, (0, model.len())).unwrap().into_iter().find(|f| f.0 == 7).unwrap().1;
        let named = |field: u64, by: u64| fields(model, graph).unwrap().into_iter().filter(|f| f.0 == field).map(|f| name(model, f.1, by).unwrap()).collect::<Vec<_>>();
        (named(1, 2), named(5, 8), named(11, 1), named(12, 1))
    }

    #[test]
    fn a_cut_keeps_only_what_lies_between_its_ends() {
        let m = model();
        // The front: up to a.
        let front = cut(&m, &[], &[("a", F32)]).unwrap();
        assert_eq!(read(&front), (vec!["a".into()], vec!["w1".into()], vec!["in".into()], vec!["a".into()]));
        // The middle: from a to b, the model's own input no longer read.
        let middle = cut(&m, &[("a", F32)], &[("b", F32)]).unwrap();
        assert_eq!(read(&middle), (vec!["b".into()], vec!["w2".into()], vec!["a".into()], vec!["b".into()]));
        // The end, fed two tensors of which it reads one.
        let end = cut(&m, &[("b", I64), ("a", F32)], &[("out", F32)]).unwrap();
        assert_eq!(read(&end), (vec!["out".into()], vec!["w3".into()], vec!["b".into()], vec!["out".into()]));
        // Uncut, it is the whole model again; its version field comes along.
        assert_eq!(read(&cut(&m, &[], &[("out", F32)]).unwrap()).0.len(), 3);
        assert_eq!(&front[..2], &m[..2]);
    }

    #[test]
    fn another_export_or_no_model_at_all_is_refused() {
        let m = model();
        assert!(cut(&m, &[("/encoder/Cast_output_0", I64)], &[("out", F32)]).is_none());
        assert!(cut(&m, &[], &[("audio", F32)]).is_none());
        assert!(cut(b"not a model", &[], &[("out", F32)]).is_none());
        assert!(cut(&m[..m.len() - 3], &[], &[("out", F32)]).is_none());
    }
}
