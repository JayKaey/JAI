//! Bohemian Rhapsody's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::{haze_ring, rod, sparkle};
use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::{FRAC_PI_2, PI};

/// A word of the phrase: which word of the song it is, its letters, where its middle stands
/// (units) and how large it is.
pub(super) struct Laid {
    pub j: usize,
    pub text: std::rc::Rc<Text>,
    pub at: Vec2,
    pub size: f32,
}

/// The words of `phrase` (in capitals where `upper`) as a block of rows at most `wide` by `high` about the
/// middle, as `block` lays them.
pub(super) fn laid(cx: &Cx, phrase: usize, upper: bool, [wide, high]: [f32; 2]) -> Vec<Laid> {
    let p = &cx.score.phrases[phrase];
    let said: Vec<String> = cx.score.words[p.first..p.first + p.n].iter().map(|w| if upper { w.text.to_uppercase() } else { w.text.clone() }).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let face = cx.face();
    let mut out = Vec::with_capacity(words.len());
    for (range, size, dy) in block(face, &words, wide, high, 1.0) {
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let own = text(face, words[i]);
            // (A little more than the face's space between the words.)
            let gap = 0.1 * (i - range.start) as f32;
            let x = (text(face, &words[range.start..=i].join(" ")).width + gap - (own.width + full + 0.1 * (range.len() - 1) as f32) / 2.0) * size;
            out.push(Laid { j: p.first + i, text: own, at: vec2(x, dy), size });
        }
    }
    out
}

/// Gilded capitals that rise from the footlights and hang under the arch, swaying: the sung word
/// catches a spotlight from above, the rest stand in softer gold, and the whole line breathes
/// slowly by the clock. The words to
/// come stand in the same place in a dim gold; a gilt rule with a diamond lies under the line.
pub(super) fn aria(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let gold = rgb(cx.look.sung);
    let paper = cx.bright();
    let loud = 0.5 + 0.5 * (t * 0.25).sin();
    let laid = laid(cx, phrase, true, [(half.x * 1.38).min(1240.0), half.y * 0.8]);
    let sway = vec2((t * 0.2).sin() * (3.0 + 5.0 * loud), 0.0);
    let breath = 1.0 + 0.045 * loud;
    let (mut low, mut wide) = (f32::MIN, 1.0f32);
    for l in &laid {
        let w = &score.words[l.j];
        let since = t - w.from;
        let at = l.at * breath + sway;
        low = low.max(at.y + l.text.reach()[1] * l.size * breath);
        wide = wide.max(at.x.abs() + l.text.width * l.size * 0.5);
        let size = l.size * breath;
        if since < 0.0 {
            // (Waiting in a dim gold, readable, in the size it will be sung in.)
            let onto = |v: Vec2| Some(mid + (at + v * size) * u);
            cx.out.word(&l.text, size * u, holo::a(gold, 0.4 * fade * smooth((t - p.from) / 0.3)), Blur::None, &|_, _| Some(STILL), &onto);
            continue;
        }
        let now = l.j == word;
        // (It brightens out of the dim gold it waited in.)
        let come = (0.4 + 0.6 * smooth(since / 0.25)) * fade;
        let [up, down] = l.text.reach();
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        let body = gold;
        let level = if now { 1.0 } else { 0.88 + 0.12 * loud };
        if now && !paper {
            // (The spot: a pool of gold behind it and a shaft of light down onto it from the arch.)
            let round = vec2(l.text.width * size * 0.5 + 0.7 * size, (up + down) * size * 0.5 + 0.5 * size) * u;
            cx.out.haze(holo::a(gold, 0.3 * come), &|x| ellipse(mid + at * u, round * (0.6 + 0.7 * x), 24));
            let top = -half.y - 20.0;
            cx.out.net(3, 5, &|a, b| (mid + vec2(at.x + (a * 2.0 - 1.0) * (24.0 + b * (l.text.width * size * 0.5 + 50.0)), mix(top, at.y - up * size, b)) * u, holo::a(gold, (1.0 - (a * 2.0 - 1.0).abs()).powf(1.6) * (0.04 + 0.1 * b) * come)));
        }
        // (A gilt rim, and within it the gold, lighter above and deeper below.)
        cx.out.outline(&l.text, size * u, holo::a(if now { Color32::WHITE } else { gold }, (if now { 0.9 } else { 0.55 }) * come), (0.03 * size).min(3.0) * u, 1.0, &onto);
        let (top, bottom) = (holo::mix(body, Color32::WHITE, if now { 0.6 } else { 0.12 }), holo::mix(body, rgb(cx.look.glow[0]), if paper { 0.15 } else if now { 0.15 } else { 0.4 }));
        cx.out.shade = Some(Box::new(move |v: Vec2| holo::mix(top, bottom, ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0))));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, level * come), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.shade = None;
    }
    // (A gilt rule under the line, a diamond in its middle; it grows when the music does.)
    if low > f32::MIN {
        let y = low + 46.0;
        let reach = (wide * 0.9).min(half.x * 0.78) * (0.8 + 0.2 * loud);
        let c = mid + (sway + vec2(0.0, y)) * u;
        let line = holo::a(gold, 0.5 * fade * smooth((t - p.from) / 0.4));
        for side in [-1.0, 1.0] {
            cx.out.net(2, 2, &|a, b| (c + vec2(side * (18.0 + a * reach) * u, (b - 0.5) * 2.2 * u), holo::a(gold, 0.55 * fade * (1.0 - a))));
        }
        let d = 11.0 * u;
        cx.out.fill(&[c + vec2(0.0, -d), c + vec2(d, 0.0), c + vec2(0.0, d), c + vec2(-d, 0.0)], line);
    }
}

/// How lit the stage is at a moment (0-1) and whether it is a solo: still in the intro, more in a
/// verse, strong in a chorus, full in a long break, falling in the outro.
fn level(cx: &Cx, t: f32) -> (f32, f32) {
    match cx.score.part(t) {
        Part::Intro { .. } => (0.15, 0.0),
        Part::Verse => (0.3, 0.0),
        Part::Chorus => (0.7, 0.0),
        Part::Break { long, .. } if long > 6.0 => (1.0, 1.0),
        Part::Break { .. } => (0.4, 0.0),
        Part::Outro { since } => (0.2 * (1.0 - smooth(since / 12.0)), 0.0),
    }
}

/// The level and solo averaged over a few seconds about now, so the curtains glide and never jump.
pub(super) fn lit(cx: &Cx) -> (f32, f32) {
    let n = 7;
    (0..n).map(|k| level(cx, cx.t + (k as f32 - 3.0) * 0.45)).fold((0.0, 0.0), |s, (a, b)| (s.0 + a / n as f32, s.1 + b / n as f32))
}

/// A theatre: crimson velvet curtains at both sides with their folds, tied back and fringed, a
/// valance and a gilded arch above, footlights along the bottom, glowing in a slow wave, a spotlight
/// and its pool on the stage. The curtains part and the light grows in the loud parts; in a
/// solo two beams cross over the stage.
pub(super) fn theatre(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let (gold, red, deep, ground) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.depth), rgb(cx.look.ground));
    let (energy, solo) = lit(cx);
    let open = (energy * 0.9 + 0.1 * (0.5 + 0.5 * (t * 0.2).sin())).clamp(0.0, 1.0);
    let edge = half.x * (0.74 + 0.2 * open);
    // (The hall behind the stage: a soft gold in the middle that grows with the light.)
    cx.out.haze(holo::a(holo::mix(gold, red, 0.5), 0.03 + 0.09 * open), &|x| ellipse(on(0.0, -0.1 * half.y), vec2(half.x * 0.9, half.y * 0.8) * (0.3 + 0.7 * x) * u, 28));
    // Three storeys of private boxes emerge as the velvet draws back.
    for side in [-1.0, 1.0] {
        for row in 0..3 {
            let box_at = |x: f32, y| on(side * half.x * (0.59 + 0.36 * x), half.y * (0.34 * row as f32 - 0.48 + 0.17 * x * x + y));
            cx.out.net(17, 3, &|x, y| (box_at(x, y * 0.15), holo::a(holo::mix(deep, red, 0.47 * (1.0 - y)), 0.88)));
            for y in [0.0, 0.12] {
                let edge = std::array::from_fn::<_, 17, _>(|k| box_at(k as f32 / 16.0, y));
                cx.out.stroke(&edge, false, u * 3.2, holo::a(gold, 0.43 + 0.49 * open));
            }
            for j in 0..7 {
                let c = box_at((j as f32 + 0.5) / 7.0, -0.042);
                cx.out.fill(&circle(c, 5.0 * u), holo::a(gold, open));
            }
        }
    }
    // (The spotlight from the arch, and its pool on the boards.)
    let cone = 0.05 + 0.09 * open;
    cx.out.net(3, 6, &|a, b| (on((a * 2.0 - 1.0) * (30.0 + b * 330.0), -0.78 * half.y + b * 1.55 * half.y), holo::a(gold, (1.0 - (a * 2.0 - 1.0).abs()).powf(1.5) * cone * (1.0 - 0.5 * b))));
    let pool = vec2(360.0 + 90.0 * open, 70.0 + 18.0 * open);
    cx.out.haze(holo::a(gold, 0.16 + 0.26 * open), &|x| ellipse(on(0.0, 0.8 * half.y), pool * (0.4 + 0.7 * x) * u, 28));
    cx.out.stroke(&ellipse(on(0.0, 0.8 * half.y), pool * 0.62 * u, 40), true, 1.4 * u, holo::a(gold, 0.3 + 0.3 * open));
    // (A solo: two beams from the upper corners cross over the stage, one gold, one crimson.)
    if solo > 0.02 {
        for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            let sweep = (t * 0.6 + k as f32 * PI).sin() * 0.4;
            let from = vec2(side * (edge - 40.0), -0.7 * half.y);
            let aim = Vec2::angled(FRAC_PI_2 + side * (0.55 - sweep));
            let side_v = vec2(-aim.y, aim.x);
            let colour = if k == 0 { gold } else { holo::mix(red, Color32::WHITE, 0.2) };
            cx.out.net(3, 6, &|a, b| (on(from.x + aim.x * b * 1.4 * half.y + side_v.x * (a * 2.0 - 1.0) * (14.0 + b * 120.0), from.y + aim.y * b * 1.4 * half.y + side_v.y * (a * 2.0 - 1.0) * (14.0 + b * 120.0)), holo::a(colour, (1.0 - (a * 2.0 - 1.0).abs()).powf(1.5) * 0.2 * solo * (1.0 - 0.6 * b))));
        }
    }
    // (Dust drifting in the light.)
    for k in 0..16 {
        let drift = (t * (0.03 + 0.02 * rnd(k, 3)) + rnd(k, 4)).fract();
        let x = (rnd(k, 5) * 2.0 - 1.0) * 300.0 * (0.3 + drift) + 20.0 * (t * 0.4 + k as f32).sin();
        let y = half.y * (0.7 - 1.5 * drift);
        cx.out.fill(&sparkle(on(x, y), (2.5 + 3.0 * rnd(k, 6)) * u), holo::a(gold, 0.35 * (1.0 - (drift * 2.0 - 1.0).abs()) * (0.4 + 0.6 * open)));
    }
    // (The curtains: folds in sin, each side; pulled in at the top, tied back below the middle.)
    for side in [-1.0f32, 1.0] {
        let tie = 0.62;
        let inner = |b: f32| side * (edge - 80.0 * (1.0 - b).powi(3) + 55.0 * (-(b - tie).abs() * 9.0).exp());
        let outer = side * (half.x + 40.0);
        let folds = 7.0 + 3.0 * (half.x / half.y).min(2.0);
        cx.out.net(36, 9, &|a, b| {
            let x = mix(outer, inner(b), a);
            let shape = (a * folds * std::f32::consts::TAU + t * 0.25 + b * 1.3).sin() * 0.5 + 0.5;
            let sag = 6.0 * b * (t * 0.7 + a * 3.0).sin();
            let c = holo::mix(deep, red, 0.05 + 0.42 * shape * (1.0 - 0.3 * b));
            (on(x + sag, mix(-half.y - 10.0, half.y + 10.0, b)), holo::a(holo::mix(c, ground, 0.25 * a), (0.92 - 0.3 * a) * (0.6 + 0.4 * open)))
        });
        // (The ridges of the folds catch the light, the inner edge a gilt fringe.)
        for f in 0..4 {
            let a = (f as f32 + 0.5) / 4.0 * 0.8;
            let ridge: Vec<Pos2> = (0..=16).map(|k| { let b = k as f32 / 16.0; on(mix(outer, inner(b), a), mix(-half.y, half.y, b)) }).collect();
            cx.out.stroke(&ridge, false, 5.0 * u, holo::a(red, 0.2 + 0.2 * open));
        }
        let fringe: Vec<Pos2> = (0..=24).map(|k| { let b = k as f32 / 24.0; on(inner(b), mix(-half.y, half.y, b)) }).collect();
        cx.out.stroke(&fringe, false, 2.4 * u, holo::a(gold, 0.45 + 0.35 * open));
        // (The tie: a gold cord with its tassel.)
        let (tx, ty) = (inner(tie), mix(-half.y, half.y, tie));
        cx.out.stroke(&[on(tx, ty), on(tx + side * 90.0, ty + 14.0), on(side * (half.x + 40.0), ty - 6.0)], false, 3.0 * u, holo::a(gold, 0.55));
        cx.out.fill(&rod(on(tx, ty), on(tx - side * 6.0, ty + 56.0), 14.0 * u), holo::a(gold, 0.6));
        cx.out.haze(holo::a(gold, 0.18 + 0.2 * open), &|x| haze_ring(on(tx, ty), (10.0 + 40.0 * x) * u));
    }
    // (The valance: a swag with a scalloped edge and a gilt fringe, the arch under it.)
    let scallop = |a: f32| -half.y + 62.0 + 34.0 * (a * PI * 9.0).sin().abs();
    cx.out.net(60, 3, &|a, b| (on((a * 2.0 - 1.0) * (half.x + 20.0), mix(-half.y - 10.0, scallop(a), b)), holo::a(holo::mix(deep, red, 0.1 + 0.2 * (a * 40.0).sin().abs()), 0.95)));
    let edge_line: Vec<Pos2> = (0..=180).map(|k| { let a = k as f32 / 180.0; on((a * 2.0 - 1.0) * (half.x + 20.0), scallop(a)) }).collect();
    cx.out.stroke(&edge_line, false, 2.4 * u, holo::a(gold, 0.7));
    let arch: Vec<Pos2> = (0..=60).map(|k| { let x = (k as f32 / 30.0 - 1.0) * edge; on(x, -0.78 * half.y * (1.0 - (x / edge).powi(4)).max(0.0).sqrt() + 12.0) }).collect();
    cx.out.stroke(&arch, false, 16.0 * u, holo::a(gold, 0.1 + 0.08 * open));
    cx.out.stroke(&arch, false, 2.8 * u, holo::a(gold, 0.6 + 0.3 * open));
    let key = on(0.0, -0.78 * half.y + 12.0);
    let d = 17.0 * u;
    cx.out.fill(&[key + vec2(0.0, -d), key + vec2(d, 0.0), key + vec2(0.0, d), key + vec2(-d, 0.0)], holo::a(gold, 0.8));
    cx.out.haze(holo::a(gold, 0.3 + 0.3 * open), &|x| haze_ring(key, (14.0 + 60.0 * x) * u));
    // (The footlights: a slow wave of light travels along the row.)
    let n = 23;
    for k in 0..n {
        let x = ((k as f32 + 0.5) / n as f32 * 2.0 - 1.0) * half.x * 0.97;
        // (The whole row breathes together, once in seven seconds.)
        let lamp = 0.8 + 0.2 * (t * 0.9).sin();
        let c = on(x, half.y - 20.0);
        cx.out.haze(holo::a(gold, 0.55 * lamp), &|s| haze_ring(c, (6.0 + 34.0 * s) * u));
        cx.out.fill(&circle(c, 5.0 * u), holo::mix(gold, Color32::WHITE, 0.5 * lamp));
        cx.out.net(2, 3, &|a, b| (on(x + (a * 2.0 - 1.0) * (6.0 + 22.0 * b), half.y - 24.0 - b * 110.0), holo::a(gold, 0.08 * lamp * (1.0 - b) * (1.0 - (a * 2.0 - 1.0).abs()))));
    }
    cx.out.stroke(&[on(-half.x, half.y - 8.0), on(half.x, half.y - 8.0)], false, 3.0 * u, holo::a(gold, 0.55));
}
