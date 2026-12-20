//! Borderless lyric grids. All coordinates, fades and fills are evaluated at the
//! playback timestamp, including the first frame after a backwards seek.
use super::*;
use crate::party_shows::records::{Motion, RECORDS};
use Motion::*;

pub(super) fn motion(key: &str) -> Option<Motion> {
    Some(match key {
        "genre-rock" => Lift,
        "genre-metal" => Cut,
        "genre-punk" => Press,
        "genre-hiphop" => Snap,
        "genre-pop" => Sweep,
        "genre-electronic" => Glide,
        "genre-indie" => Drift,
        "genre-cinematic" => Fade,
        "genre-unknown" => Plain,
        _ => RECORDS.iter().find(|r| r.song.show.title == key)?.motion,
    })
}

fn light(cx: &mut Cx, key: &str, motion: Motion) {
    let (mid, half, t) = (cx.mid, cx.half * cx.u, cx.t);
    let [a, b, c] = cx.look.glow.map(rgb);
    let ground = rgb(cx.look.ground);
    let lift = if motion == Lift {
        let n = cx.score.phrases.partition_point(|p| p.from <= t);
        cx.score.phrases[n.saturating_sub(4)..(n+4).min(cx.score.phrases.len())].iter().filter(|p| p.chorus)
            .map(|p| smooth((t - p.from + 1.4) / 1.4) * smooth((p.until + 1.4 - t) / 1.4)).fold(0.0, f32::max)
    } else { 0.0 };
    let drift = (t * 0.077).sin();
    // A continuous field rather than individual light sprites. Soft falloff
    // through the reading area keeps even near-white cover art behind the words.
    cx.out.net(35, 29, &|x,y| {
        let v = vec2(x * 2.0 - 1.0, y * 2.0 - 1.0);
        let edge = v.length_sq() * 0.5;
        let (w, hue) = match motion {
            Lift => ((1.0-y).powi(3) * (0.32 + 0.14 * lift), a),
            Cut => (0.33 * (1.0 - (x - 0.84 + y * 0.4 + drift * 0.06).abs() * 3.0).max(0.0), b),
            Press => (0.24 * x * (1.0-y), a),
            Snap => (0.09 * x, b),
            Glide => (0.42 * (-13.0 * (v.y - 0.55).abs()).exp(), holo::mix(a, b, x)),
            Sweep | Plain => {
                let wave = (v.x * 2.7 + 0.55 * drift + v.y).sin() * 0.5 + 0.5;
                ((0.09 + edge * 0.43) * if motion == Plain { 0.55 } else { 1.0 }, holo::mix(holo::mix(a, b, wave), c, y * y))
            }
            Drift => (0.28 * (1.0 - x) * (1.0 - y * 0.65), a),
            Fade => (0.16 * (1.0 - v.y.abs()), b),
        };
        (mid + v * half, holo::mix(ground, hue, w))
    });
    kit::paint(cx, key);
    // Screen-wide exposure falloff. No local plate follows the glyph bounds.
    cx.out.net(9, 9, &|x, y| {
        let v = vec2(x, y) * 2.0 - Vec2::splat(1.0);
        (mid + v * half, holo::a(Color32::BLACK, 0.36 - 0.14 * v.length_sq().min(1.0)))
    });
    if motion == Cut {
        for i in 0..180 {
            let at = mid + vec2(2.0 * rnd(i, 41) - 1.0, 2.0 * rnd(i, 6) - 1.0) * half;
            cx.out.stroke(&[at, at + vec2(half.x * 0.23, -cx.u)], false, cx.u, holo::a(Color32::WHITE, 0.04));
        }
    }
    if key == "genre-electronic" {
        let seconds = t.max(0.0) as u32;
        cx.line(Face::Narrow, &format!("{:02}  /  {:02}", seconds / 60, seconds % 60),
            vec2(-0.82, 0.65) * cx.half, [cx.half.min_elem() * 0.052, 1.0, 0.0, 0.0], holo::a(rgb(cx.look.sung), 0.75));
    }
    if cx.score.stage == Stage::Cinema {
        let h = picture(half);
        for sign in [-1.0, 1.0] {
            cx.out.net(2, 2, &|x,y| (mid + vec2((2.0*x-1.0)*half.x, sign * mix(h, half.y, y)), Color32::BLACK));
        }
    }
}

pub(super) fn paint(cx: &mut Cx, scene: &Scene, key: &str, motion: Motion) {
    light(cx, key, motion);
    let Some((index, active)) = cx.score.at(cx.t) else {
        return breaks::card(cx, scene);
    };
    let phrases = &cx.score.phrases;
    let ph = &phrases[index];
    let elapsed = cx.t - ph.from;
    let (duration, rise, lead, stretch, tracking): (f32, f32, f32, f32, f32) = match motion {
        Lift => (0.21, 0.045, 1.06, 1.0, -0.012),
        Cut => (0.045, 0.0, 1.02, 0.88, 0.008),
        Press => (0.085, 0.0, 0.99, 0.91, -0.018),
        Snap => (0.135, 0.095, 1.08, 1.0, -0.014),
        Sweep => (0.47, 0.10, 1.26, 1.0, 0.008),
        Glide => (0.23, 0.0, 1.16, 1.16, 0.045),
        Drift => (0.65, 0.058, 1.25, 1.0, 0.012),
        Fade => (0.72, 0.0, 1.28, 1.02, 0.105),
        Plain => (0.29, 0.04, 1.18, 1.0, 0.0),
    };
    let enter = smooth(elapsed / duration.min((ph.until - ph.from) * 0.5).max(0.01));
    let tall = cx.half.x < cx.half.y;
    let (align, x, y, width) = match cx.score.stage {
        Stage::Left => (0.0, -0.80, -0.06, 1.38),
        Stage::Right if motion == Press => (0.0, -0.58, 0.04, 1.38),
        Stage::Right => (1.0, 0.80, -0.10, 1.42),
        Stage::Low => (0.5, 0.0, 0.22, 1.62),
        Stage::High => (0.5, 0.0, -0.23, 1.57),
        Stage::Cinema => (0.5, 0.0, 0.02, 1.52),
        Stage::Whole if key == "genre-indie" => (0.0, -0.64, 0.11, 1.35),
        _ => (0.5, 0.0, 0.0, 1.60),
    };
    let wide = cx.half.x * if tall { 1.64 } else { width };
    let x = if tall { (align - 0.5) * 1.64 } else { x };
    let axis = vec2(x, y) * cx.half;
    let size = cx.half.min_elem() * match motion {
        Fade => 0.163, Drift => 0.192, Press | Cut => 0.255, _ => 0.222,
    };
    let face = match key {
        "genre-punk" => Face::HeavySlanted,
        "genre-hiphop" | "genre-electronic" => Face::Wide,
        "genre-indie" => Face::Book,
        "genre-cinematic" => Face::Didone,
        "genre-unknown" | "genre-pop" => Face::Plain,
        _ => cx.face(),
    };
    let caps = matches!(motion, Lift | Cut | Press | Glide | Fade);
    let colour = rgb(cx.look.sung);
    let accent = holo::mix(rgb(cx.look.mark), colour, 0.48);
    let offset = if motion == Snap { 1.0 - spring(elapsed, 0.19, 0.92) } else { 1.0 - enter };
    let mut origin = axis + vec2(if motion == Glide { (enter - 1.0) * 0.045 * wide } else { 0.0 }, rise * offset * cx.half.y);
    if motion == Drift { origin.y -= size * 0.08 * smooth(elapsed / 4.0); }

    let words = &cx.score.words[ph.first..ph.first + ph.n];
    let set: Vec<_> = words.iter().map(|w| if caps { text(face, &w.text.to_uppercase()) } else { text(face, &w.text) }).collect();
    let lengths: Vec<_> = set.iter().map(|w| w.width + tracking * w.letters.len().saturating_sub(1) as f32).collect();
    let measure = |slice: &[f32]| slice.iter().sum::<f32>() + 0.26 * slice.len().saturating_sub(1) as f32;
    let full = measure(&lengths);
    // Balance two lines on the word boundary that minimises the longer one.
    let split = if full * size * stretch > wide && ph.n > 1 {
        (1..ph.n).min_by(|&a,&b| {
            let longest = |i| measure(&lengths[..i]).max(measure(&lengths[i..]));
            longest(a).total_cmp(&longest(b))
        }).unwrap_or(ph.n)
    } else { ph.n };
    let longest = measure(&lengths[..split]).max(measure(&lengths[split..]));
    let em = size.min(wide / (longest.max(0.1) * stretch));
    let two = split < ph.n;
    let alpha = if matches!(motion, Fade | Drift | Sweep) { 0.56 + 0.44 * enter } else { 0.83 + enter * 0.17 };
    let space = if two { em * lead * 0.5 } else { 0.0 };
    for (row, range) in [0..split, split..ph.n].into_iter().enumerate() {
        let mut x = origin.x - align * measure(&lengths[range.clone()]) * em * stretch;
        let y = origin.y + if row == 0 { -space } else { space };
        for j in range {
            let w = &words[j];
            let width = lengths[j] * em * stretch;
            let at = cx.mid + vec2(x + width * 0.5, y) * cx.u;
            let is = j + ph.first == active;
            let ink = if is { colour } else if j + ph.first < active { rgb(cx.look.past) } else { rgb(cx.look.next) };
            let ink = if is && matches!(motion, Press | Glide) { accent } else if !is && !matches!(motion, Sweep | Drift) {
                holo::mix(ink, rgb(cx.look.ground), 0.21)
            } else { ink };
            let pixel = em * cx.u;
            let onto = |v: Vec2| Some(at + v * vec2(stretch, 1.0) * pixel);
            if is && motion == Sweep {
                cx.blurred(pixel * 0.055, |cx| cx.out.word(&set[j], pixel, holo::a(accent, 0.24 * alpha), Blur::Few, &|_, _| Some(STILL), &onto));
                let fill = ((cx.t - w.from) / (w.to - w.from).max(0.01)).clamp(0.0, 1.0);
                let front = at.x + width * cx.u * (fill - 0.5);
                cx.out.tint = Some(Box::new(move |p| holo::mix(accent, colour, smooth((front - p.x) / (pixel * 0.24) + 0.5))));
            }
            cx.out.word(&set[j], pixel, holo::a(ink, alpha), Blur::None,
                &|letter, _| Some(Pose {
                    by: vec2((letter.i as f32 - (letter.n - 1) as f32 * 0.5) * tracking, 0.0),
                    lean: if motion == Drift && is { 0.13 } else { 0.0 }, ..STILL
                }), &onto);
            cx.out.tint = None;
            if is && matches!(motion, Snap | Cut | Lift | Glide) {
                let start = at + vec2(-width * 0.5 * cx.u, pixel * 0.57);
                cx.out.stroke(&[start, start + vec2(width * cx.u, 0.0)], false, (pixel * 0.027).max(cx.out.pixel()), rgb(cx.look.mark));
            }
            x += width + 0.26 * stretch * em;
        }
    }
    // Neighbours occupy their own baselines. Do not preview across a solo.
    let unit = size * if motion == Press { 0.38 } else { 0.32 };
    for (next, i) in [(false, index.checked_sub(1)), (true, Some(index + 1))] {
        let Some(other) = i.and_then(|i| phrases.get(i)) else { continue };
        if (next && other.from - ph.until > 1.5) || (!next && ph.from - other.until > 1.5) { continue }
        let line = cx.said(other.first..other.first + other.n);
        let small = if matches!(motion, Press | Snap) { Face::Bold } else { Face::Plain };
        let height = unit.min(wide / text(small, &line).width.max(0.1)).min(em * 0.65);
        let dy = space + size * if motion == Sweep { 1.24 } else { 0.99 };
        let mut at = origin + vec2(0.0, if next { dy } else { -dy });
        if motion == Press && !tall { at.x += if next { -0.08 } else { 0.045 } * wide; }
        let value = if next { 0.78 } else { 0.49 };
        cx.line(small, &line, at, [height, 1.0, 0.0, align], holo::a(rgb(cx.look.past), value * alpha));
    }
}
