//! T.N.T.'s own show (`party_shows`): its style and what stands behind it.

use super::super::draw::{haze_ring, rod};
use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

/// The words of `phrase` in capitals as a block at most `wide` by `high`: which word of the song
/// each is, its letters, where its middle stands (units) and how large it is.
fn lay(cx: &Cx, phrase: usize, wide: f32, high: f32) -> Vec<(usize, Rc<Text>, Vec2, f32)> {
    let p = &cx.score.phrases[phrase];
    let said: Vec<String> = cx.score.words[p.first..p.first + p.n].iter().map(|w| w.text.to_uppercase()).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let face = cx.face();
    let mut out = Vec::with_capacity(words.len());
    for (range, size, y) in block(face, &words, wide, high, 1.0) {
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let own = text(face, words[i]);
            let x = (text(face, &words[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size;
            out.push((p.first + i, own, vec2(x, y - 30.0), size));
        }
    }
    out
}

/// Where the spark of a fuse stands (units across) at `t`, along the `(time, x)` keys it passes.
fn spark_x(keys: &[(f32, f32)], t: f32) -> f32 {
    let k = keys.partition_point(|key| key.0 <= t).clamp(1, keys.len() - 1);
    let ((t0, x0), (t1, x1)) = (keys[k - 1], keys[k]);
    mix(x0, x1, ((t - t0) / (t1 - t0).max(0.01)).clamp(0.0, 1.0))
}

/// T.N.T.'s own: a lit fuse runs along under each row of the line, a spark and its burnt trail;
/// the word it reaches goes off into place (a flash, a shockwave, chips flying and landing on the
/// fuse) and smoulders, glowing and smoking, until the line goes.
pub(super) fn fuse(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let on = |v: Vec2| mid + v * u;
    let words = lay(cx, phrase, (half.x * 1.5).min(1400.0), (half.y * 0.95).min(800.0));
    let [fire, _, gold] = cx.look.glow.map(rgb);
    let (sung, past, next) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.next));
    let ghost = holo::mix(next, past, 0.3);
    let grey = Color32::from_gray(150);
    // (One fuse for each row: along under its words, the spark reaching each word's middle when it is sung.)
    let mut rows: Vec<(f32, Vec<(f32, f32)>, [f32; 2])> = Vec::new();
    for (j, text, at, size) in &words {
        let [_, down] = text.reach();
        let (y, edge) = (at.y + down * size + 30.0, [at.x - text.width * size / 2.0, at.x + text.width * size / 2.0]);
        match rows.iter_mut().find(|r| (r.0 - y).abs() < size * 0.6) {
            Some(row) => {
                row.0 = row.0.max(y);
                row.1.push((score.words[*j].from, at.x));
                row.2 = [row.2[0].min(edge[0]), row.2[1].max(edge[1])];
            }
            None => rows.push((y, vec![(score.words[*j].from, at.x)], edge)),
        }
    }
    let bucket = (t * 30.0) as usize;
    for (ri, (y, keys, [left, right])) in rows.iter_mut().enumerate() {
        let (y, left, right) = (*y, *left - 130.0, *right + 110.0);
        keys.insert(0, (keys[0].0 - 0.45, left));
        let end = keys[keys.len() - 1].0 + 0.4;
        keys.push((end, right));
        let alive = t >= keys[0].0 && t <= end;
        let sx = if t < keys[0].0 { left } else { spark_x(keys, t) };
        let cord = |x: f32| vec2(x, y + 4.0 * (x * 0.03).sin());
        let line = |a: f32, b: f32, twist: f32| -> Vec<Pos2> { (0..=((b - a).abs() / 26.0).ceil().max(1.0) as usize).map(|i| { let x = mix(a, b, i as f32 / ((b - a).abs() / 26.0).ceil().max(1.0)); on(cord(x) + vec2(0.0, twist * (x * 0.2).sin())) }).collect() };
        // (Cord not yet burnt, twisted; the burnt trail behind the spark, glowing near it.)
        if sx < right {
            cx.out.stroke(&line(sx, right, 0.0), false, 6.0 * u, holo::a(grey, 0.85 * fade));
            cx.out.stroke(&line(sx, right, 1.6), false, 1.4 * u, holo::a(Color32::WHITE, 0.3 * fade));
        }
        if sx > left {
            cx.out.stroke(&line(left, sx.min(right), 0.0), false, 3.4 * u, holo::a(Color32::BLACK, 0.55 * fade));
            for i in 0..8 {
                let (a, b) = (sx - 34.0 * (i + 1) as f32, sx - 34.0 * i as f32);
                if b > left && alive {
                    let heat = (1.0 - i as f32 / 8.0).powi(2);
                    cx.out.stroke(&line(a.max(left), b, 0.0), false, 3.2 * u, holo::a(holo::mix(fire, gold, heat), 0.85 * heat * fade));
                }
            }
        }
        if !alive {
            continue;
        }
        // (The spark: a bloom, a white-hot head and a few rays, and sparks falling from it.)
        let go = smooth((end - t) / 0.15) * fade;
        let head = on(cord(sx));
        cx.out.haze(holo::a(gold, 0.55 * go), &|s| haze_ring(head, (10.0 + 70.0 * s) * u));
        cx.out.fill(&circle(head, 6.5 * u), holo::a(holo::mix(sung, Color32::WHITE, 0.5), go));
        for k in 0..7 {
            let n = ri * 100 + k + bucket * 31;
            let way = Vec2::angled(rnd(n, 41) * TAU) * (14.0 + 24.0 * rnd(n, 42)) * u;
            cx.out.stroke(&[head, head + way], false, 1.8 * u, holo::a(gold, go));
        }
        for k in 0..16usize {
            let age = (t * 3.0 + rnd(ri * 50 + k, 43)).rem_euclid(1.0) * 0.6;
            let tb = t - age;
            if tb < keys[0].0 {
                continue;
            }
            let (s, n) = (age / 0.6, ri * 50 + k);
            let p = cord(spark_x(keys, tb)) + vec2((rnd(n, 44) - 0.5) * 240.0 * age, (-60.0 - 220.0 * rnd(n, 45)) * age + 900.0 * age * age);
            cx.out.fill(&haze_ring(on(p), (2.6 - 1.2 * s) * u), holo::a(holo::mix(gold, fire, s), (1.0 - s) * go));
        }
    }
    for (j, text, at, size) in &words {
        let w = &score.words[*j];
        let (since, size, at) = (t - w.from, *size, *at);
        let [up, down] = text.reach();
        let wide = text.width * size;
        if since < 0.0 {
            // (Primed as the spark comes close.)
            let prime = smooth(1.0 + since / 0.3);
            let onto = |v: Vec2| Some(mid + (at + v * size) * u);
            cx.out.outline(text, size * u, holo::a(holo::mix(ghost, gold, prime), (0.9 + 0.1 * prime) * fade), (1.8 + 1.4 * prime) * u, 1.0, &onto);
            continue;
        }
        let y_floor = rows.iter().map(|r| r.0).filter(|y| *y > at.y).fold(f32::MAX, f32::min);
        let heat = if t < w.to { 1.0 } else { (-(t - w.to) * 3.0).exp() };
        // (It lands larger and settles, shaking with the blast.)
        let grown = size * (1.0 + 0.22 * (1.0 - spring(since, 0.28, 0.55)));
        let at = at + vec2((since * 120.0).sin(), (since * 97.0).cos()) * 8.0 * (-since * 12.0).exp();
        let onto = |v: Vec2| Some(mid + (at + v * grown) * u);
        let round = vec2(wide / 2.0 + 0.45 * grown, (up + down) * grown / 2.0 + 0.3 * grown) * u;
        let smoulder = 0.1 + 0.06 * (t * 5.0 + *j as f32 * 1.7).sin() + 0.45 * (-since * 5.0).exp();
        cx.out.haze(holo::a(fire, smoulder * fade), &|x| ellipse(mid + at * u, round * (0.7 + 0.6 * x), 24));
        cx.out.haze(holo::a(gold, 0.75 * (-since * 16.0).exp() * fade), &|x| ellipse(mid + at * u, round * (0.8 + 1.6 * x), 24));
        cx.out.word(text, grown * u, holo::a(holo::mix(past, sung, heat), fade), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.outline(text, grown * u, holo::a(gold, (0.2 + 0.6 * (-since * 1.5).exp()) * fade), 1.4 * u, 1.0, &onto);
        // (The shockwave: a thin ring running out from the word.)
        if since < 0.4 {
            let r = 40.0 + 260.0 * (since / 0.4).powf(0.6);
            cx.out.stroke(&ellipse(on(at), vec2(r, r) * u, 90), true, (1.0 + 3.0 * (1.0 - since / 0.4)) * u, holo::a(holo::mix(gold, sung, 0.5), (1.0 - since / 0.4) * fade));
        }
        // (Chips thrown out, falling, landing on the fuse and lying dark until they are swept off.)
        for k in 0..14usize {
            let n = *j * 19 + k;
            let (vel, g) = (Vec2::angled(-FRAC_PI_2 + (rnd(n, 81) - 0.5) * TAU * 0.8) * (380.0 + 620.0 * rnd(n, 82)), 2000.0);
            let start = at + vec2((rnd(n, 83) - 0.5) * wide, (rnd(n, 84) - 0.5) * 0.5 * (up + down) * size);
            let floor = y_floor.min(start.y + 400.0) - 4.0 - 10.0 * rnd(n, 85);
            let land = ((-vel.y + (vel.y * vel.y - 2.0 * g * (start.y - floor)).max(0.0).sqrt()) / g).max(0.0);
            let flying = since < land;
            let s = since.min(land);
            let pos = if flying { start + vec2(vel.x * s, vel.y * s + 0.5 * g * s * s) } else { vec2(start.x + vel.x * land, floor) };
            let alpha = fade * (1.0 - smooth((since - 2.4) / 1.2));
            if alpha <= 0.01 {
                continue;
            }
            let (r, turn) = (3.0 + 5.0 * rnd(n, 86), rnd(n, 87) * TAU + (rnd(n, 88) - 0.5) * 24.0 * s);
            let quad: Vec<Pos2> = [(-1.0, -0.6), (1.0, -0.6), (1.0, 0.6), (-1.0, 0.6)].iter().map(|(x, y)| on(pos + Rot2::from_angle(turn) * vec2(*x * r, *y * r))).collect();
            let colour = if flying { holo::mix(gold, fire, (since / 0.5).min(1.0)) } else { holo::mix(Color32::BLACK, past, 0.3 + 0.25 * (-(since - land) * 2.0).exp()) };
            cx.out.fill(&quad, holo::a(colour, alpha));
        }
        // (Smoke from the word, thin, rising and spreading.)
        if since > 0.2 {
            for k in 0..2usize {
                let life = (t * 0.45 + rnd(*j * 2 + k, 91)).rem_euclid(1.0);
                let p = vec2(at.x + (rnd(*j * 2 + k, 92) - 0.5) * wide * 0.8 + 24.0 * (life * 5.0).sin(), at.y - up * size - 200.0 * life);
                cx.out.haze(holo::a(Color32::from_gray(110), 0.13 * smooth(life * 5.0) * (1.0 - life) * fade), &|s| haze_ring(on(p), (14.0 + 50.0 * life) * (0.4 + s) * u));
            }
        }
    }
}

/// How strong the show is at `t` (0-1) and whether a chorus is on.
fn feel(cx: &Cx, t: f32) -> (f32, bool) {
    let big = cx.score.phrases.iter().rev().find(|p| p.from <= t).is_some_and(|p| p.chorus && t < p.until + 2.5);
    let power = match cx.score.part(t) {
        Part::Intro { left } => 0.25 + 0.5 * t / (t + left).max(0.1),
        Part::Break { long, .. } if long > 6.0 => 1.0,
        Part::Outro { since } => (0.7 - since / 8.0).max(0.12),
        _ if big => 1.0,
        _ => 0.62,
    };
    (power, big)
}

/// A crate of dynamite standing on its `base` (units), `w` wide, hopping by `hop`: its sticks
/// showing above, two with a lit fuse, its front stencilled; `side` is -1 at the left.
fn crate_of(cx: &mut Cx, base: Vec2, w: f32, hop: f32, side: f32) {
    let (mid, u, t) = (cx.mid, cx.u, cx.t);
    let on = |v: Vec2| mid + v * u;
    let [fire, _, gold] = cx.look.glow.map(rgb);
    let (sung, past) = (rgb(cx.look.sung), rgb(cx.look.past));
    let (ch, wood) = (w * 0.62, holo::mix(fire, Color32::BLACK, 0.72));
    let top = base.y - ch - hop;
    let n = 6usize;
    let sw = w / n as f32 * 0.84;
    for i in 0..n {
        let x = base.x + ((i as f32 + 0.5) / n as f32 - 0.5) * w * 0.9;
        let tall = 70.0 + 30.0 * rnd(i + (side as i32 + 2) as usize * 9, 101);
        let c = vec2(x, top - tall / 2.0 + 6.0);
        cx.out.fill(&rounded(on(c), vec2(sw, tall) * u, sw * 0.3 * u), holo::a(holo::mix(past, Color32::BLACK, 0.22), 1.0));
        cx.out.stroke(&[on(c + vec2(-sw * 0.25, -tall * 0.45)), on(c + vec2(-sw * 0.25, tall * 0.4))], false, 2.0 * u, holo::a(holo::mix(past, Color32::WHITE, 0.4), 0.5));
        for band in [-0.2, 0.25] {
            cx.out.stroke(&[on(c + vec2(-sw / 2.0, tall * band)), on(c + vec2(sw / 2.0, tall * band))], false, 3.0 * u, holo::a(Color32::BLACK, 0.45));
        }
        // (A fuse with a spark on two of them.)
        if i == 1 || i == 4 {
            let tip = vec2(x + side * -16.0, top - tall - 34.0);
            let wire: Vec<Pos2> = [vec2(x, top - tall + 6.0), vec2(x + 4.0, top - tall - 16.0), tip].iter().map(|v| on(*v)).collect();
            cx.out.stroke(&wire, false, 2.2 * u, holo::a(Color32::from_gray(150), 0.9));
            let flick = 0.6 + 0.4 * (t * 37.0 + i as f32 * 2.0).sin().abs();
            cx.out.haze(holo::a(gold, 0.55 * flick), &|s| haze_ring(on(tip), (4.0 + 20.0 * s) * u));
            cx.out.fill(&circle(on(tip), 3.2 * u), holo::a(holo::mix(sung, Color32::WHITE, 0.5), 1.0));
        }
    }
    let body = rounded(on(vec2(base.x, top + ch / 2.0)), vec2(w, ch) * u, 5.0 * u);
    cx.out.fill(&body, holo::a(wood, 1.0));
    for k in 1..3 {
        let y = top + ch * k as f32 / 3.0;
        cx.out.stroke(&[on(vec2(base.x - w / 2.0, y)), on(vec2(base.x + w / 2.0, y))], false, 2.0 * u, holo::a(holo::mix(fire, Color32::BLACK, 0.9), 0.9));
    }
    cx.out.stroke(&body, true, 1.6 * u, holo::a(holo::mix(fire, sung, 0.2), 0.4));
    let tnt = text(Face::Heavy, "TNT");
    let size = w * 0.5 / tnt.width.max(0.3);
    let c = vec2(base.x, top + ch / 2.0);
    cx.out.word(&tnt, size * u, holo::a(sung, 0.92), Blur::None, &|_, _| Some(STILL), &|v| Some(on(c + v * size)));
}

/// Crates of red dynamite at the lower corners, a hazard-stripe band along the bottom, smoke
/// puffs and dust shaken loose on the hits; in the solo a chain of blasts along the bottom.
pub(super) fn blast(cx: &mut Cx) {
    let (mid, u, half, t, kick) = (cx.mid, cx.u, cx.half, cx.t, cx.kick);
    let on = |v: Vec2| mid + v * u;
    let [fire, red, gold] = cx.look.glow.map(rgb);
    let sung = rgb(cx.look.sung);
    let (power, _) = feel(cx, t);
    let beat = 60.0 / 126.0;
    let solo_into = match cx.score.part(t) {
        Part::Break { long, into } if long > 6.0 => Some(into),
        _ => None,
    };
    // (The glow of the floor, and the band of hazard stripes along it.)
    cx.out.haze(holo::a(red, (0.14 + 0.1 * kick) * power), &|x| ellipse(on(vec2(0.0, half.y)), vec2(half.x * (0.7 + 0.5 * x), 170.0 * (0.5 + x)) * u, 20));
    let (top, bottom) = (half.y - 54.0, half.y + 6.0);
    cx.out.fill(&[on(vec2(-half.x - 80.0, top)), on(vec2(half.x + 80.0, top)), on(vec2(half.x + 80.0, bottom)), on(vec2(-half.x - 80.0, bottom))], holo::a(Color32::BLACK, 0.85));
    let (pitch, scroll) = (80.0, (t * 14.0).rem_euclid(80.0));
    for i in 0..=((2.0 * half.x + 160.0) / pitch) as i32 + 1 {
        let x0 = -half.x - 80.0 + i as f32 * pitch + scroll;
        cx.out.fill(&[on(vec2(x0, top)), on(vec2(x0 + 40.0, top)), on(vec2(x0 - 18.0, bottom)), on(vec2(x0 - 58.0, bottom))], holo::a(sung, 0.62));
    }
    for y in [top, bottom - 6.0] {
        cx.out.stroke(&[on(vec2(-half.x - 80.0, y)), on(vec2(half.x + 80.0, y))], false, 1.6 * u, holo::a(fire, 0.6));
    }
    // (The hits on the beat: every one in the chorus, every other otherwise.)
    let k_now = (t / beat).floor() as i64;
    let w = (half.x * 0.32).min(270.0);
    let tops = [vec2(-half.x + w * 0.62, top - w * 0.62), vec2(half.x - w * 0.62, top - w * 0.62)];
    let mut hop = 0.0f32;
    for k in (k_now - 5).max(0)..=k_now {
        let (tk, since) = (k as f32 * beat, t - k as f32 * beat);
        let (pw, big) = feel(cx, tk);
        if (!big && k % 2 != 0) || matches!(cx.score.part(tk), Part::Intro { .. }) && k % 4 != 0 {
            continue;
        }
        let k = k as usize;
        hop = hop.max(10.0 * pw * (-since * 14.0).exp());
        for (side, tip) in tops.iter().enumerate() {
            let flash = 0.35 * pw * (-since * 14.0).exp();
            if flash > 0.01 {
                cx.out.haze(holo::a(gold, flash), &|s| haze_ring(on(*tip), (40.0 + 140.0 * s) * u));
            }
            if since < 2.6 {
                let life = since / 2.6;
                let inward = if side == 0 { 1.0 } else { -1.0 };
                let p = *tip + vec2(inward * (30.0 + 60.0 * life) + (rnd(k * 2 + side, 96) - 0.5) * 40.0, -30.0 - 190.0 * life.powf(0.6));
                let colour = holo::mix(fire, Color32::from_gray(118), smooth(since / 0.4));
                cx.out.haze(holo::a(colour, 0.36 * pw * (1.0 - life).powi(2) * smooth(since * 8.0)), &|s| ellipse(on(p), vec2(1.0, 0.8) * (50.0 + 140.0 * life) * (0.3 + s) * u, 16));
            }
        }
        // (Dust shaken from the top edge.)
        if since < 1.4 {
            for q in 0..12usize {
                let n = k * 12 + q;
                let x = (rnd(n, 95) * 2.0 - 1.0) * half.x;
                let y = -half.y + 10.0 + since * (90.0 + 240.0 * rnd(n, 97));
                let edge = 0.4 + 0.6 * smooth((x.abs() / half.x - 0.2) / 0.5);
                cx.out.fill(&haze_ring(on(vec2(x, y)), (1.5 + 2.0 * rnd(n, 98)) * u), holo::a(holo::mix(Color32::from_gray(190), sung, 0.2), 0.4 * pw * edge * (1.0 - since / 1.4)));
            }
        }
    }
    for s in [-1.0, 1.0] {
        crate_of(cx, vec2(s * (half.x - w * 0.62 - 10.0), top + 4.0), w, hop + 3.0 * kick, s);
    }
    // (The solo: blasts chained along the floor, one after another, there and back.)
    if let Some(into) = solo_into {
        let period = 0.36;
        let i_now = (into / period).floor() as i64;
        let base = half.y - 34.0;
        let x_of = |i: i64| {
            let ph = (i as f32 * 0.09).rem_euclid(2.0);
            ((if ph < 1.0 { ph } else { 2.0 - ph }) * 2.0 - 1.0) * half.x * 0.9
        };
        for i in (i_now - 6).max(0)..=i_now {
            let s = into - i as f32 * period;
            if s > 2.4 {
                continue;
            }
            let (x, root) = (x_of(i), s.sqrt());
            let prev = x_of((i - 1).max(0));
            cx.out.stroke(&[on(vec2(prev, base)), on(vec2(x, base))], false, 3.0 * u, holo::a(gold, (1.0 - s / 0.4).max(0.0)));
            cx.out.haze(holo::a(sung, 0.95 * (-s * 5.0).exp()), &|q| haze_ring(on(vec2(x, base - 30.0)), (60.0 + 220.0 * smooth(s / 0.2)) * (0.3 + q) * u));
            let ball = (1.0 - s / 1.7).max(0.0).powf(1.5);
            cx.out.haze(holo::a(fire, 0.9 * ball), &|q| ellipse(on(vec2(x, base - 60.0 - 90.0 * root)), vec2(110.0 + 150.0 * root, 90.0 + 150.0 * root) * (0.3 + 0.7 * q) * u, 20));
            cx.out.haze(holo::a(red, 0.5 * ball), &|q| ellipse(on(vec2(x, base - 60.0 - 90.0 * root)), vec2(130.0 + 160.0 * root, 100.0 + 150.0 * root) * (0.3 + 0.7 * q) * u, 20));
            // (A jagged flash at the first instant, then a boiling ball of fire made of round lobes.)
            if s < 0.4 {
                let big = 60.0 + 230.0 * smooth(s / 0.12);
                let star: Vec<Pos2> = (0..28).map(|k| on(vec2(x, base - 40.0) + Vec2::angled(k as f32 * TAU / 28.0) * big * if k % 2 == 0 { 0.7 + 0.5 * rnd(i as usize * 28 + k, 113) } else { 0.32 })).collect();
                cx.out.fill(&star, holo::a(holo::mix(gold, sung, 0.6), (-s * 7.0).exp()));
            }
            for k in 0..7usize {
                let n = i as usize * 7 + k;
                let c = vec2(x + (rnd(n, 114) - 0.5) * 220.0 * root, base - 30.0 - 150.0 * root * (0.3 + rnd(n, 115)));
                let r = (36.0 + 80.0 * root) * (0.7 + 0.6 * rnd(n, 116));
                cx.out.fill(&circle(on(c), r * 1.25 * u), holo::a(red, 0.55 * ball));
                cx.out.fill(&circle(on(c), r * u), holo::a(fire, 0.8 * ball));
                cx.out.fill(&circle(on(c), r * 0.55 * u), holo::a(gold, 0.8 * (-s * 3.0).exp()));
            }
            if s < 0.5 {
                cx.out.stroke(&ellipse(on(vec2(x, base)), vec2(40.0 + 500.0 * s, 8.0 + 90.0 * s) * u, 40), true, 2.4 * u, holo::a(gold, (1.0 - s / 0.5) * 0.7));
            }
            let smoke = 0.4 * smooth(s * 3.0) * (1.0 - s / 2.4);
            cx.out.haze(holo::a(Color32::from_gray(90), smoke), &|q| haze_ring(on(vec2(x + 20.0 * s, base - 120.0 - 200.0 * s.powf(0.6))), (50.0 + 80.0 * s) * (0.3 + q) * u));
            for k in 0..8usize {
                let n = i as usize * 8 + k;
                let (vx, vy) = ((rnd(n, 111) - 0.5) * 520.0, 380.0 + 420.0 * rnd(n, 112));
                let pos = |q: f32| vec2(x + vx * q, base - vy * q + 700.0 * q * q);
                if s < 1.2 {
                    cx.out.fill(&rod(on(pos((s - 0.04).max(0.0))), on(pos(s)), 3.4 * u), holo::a(holo::mix(gold, fire, s / 1.2), 1.0 - s / 1.2));
                }
            }
        }
    }
}
