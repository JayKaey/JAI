//! Immigrant Song's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::{haze_ring, rod, sparkle};
use super::super::type_::Shape;
use super::backdrops::ellipse;
use super::*;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

/// A word of a phrase laid out with the others: which word of the song it is, its letters, where
/// its middle stands (units) and how large it is.
pub(super) struct Laid {
    pub j: usize,
    pub text: Rc<Text>,
    pub at: Vec2,
    pub size: f32,
}

/// The words of `phrase` (in capitals where `upper`) as a block at most `wide` by `high` about
/// `y`, its rows `lead` of their size apart.
pub(super) fn lay(cx: &Cx, phrase: usize, face: Face, upper: bool, [wide, high, lead, y]: [f32; 4]) -> Vec<Laid> {
    let p = &cx.score.phrases[phrase];
    let said: Vec<String> = cx.score.words[p.first..p.first + p.n].iter().map(|w| if upper { w.text.to_uppercase() } else { w.text.clone() }).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let mut out = Vec::with_capacity(words.len());
    for (range, size, dy) in block(face, &words, wide, high, lead) {
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let own = text(face, words[i]);
            let x = (text(face, &words[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size;
            out.push(Laid { j: p.first + i, text: own, at: vec2(x, y + dy), size });
        }
    }
    out
}

/// A letter's cut edge, as far as `part` of each of its lines (0-1) has been traced: straight
/// pieces, as a chisel leaves them. Returns where the chisel stands.
fn trace(cx: &mut Cx, shape: &Shape, part: f32, width: f32, colour: Color32, onto: &dyn Fn(Vec2) -> Pos2) -> Option<Pos2> {
    let cut = shape.cut(0.006);
    let (mut start, mut tip) = (0, None);
    for end in &cut.ends {
        let line: Vec<Pos2> = cut.points[start..*end].iter().map(|v| onto(*v)).collect();
        let upto = ((line.len() as f32 * part).round() as usize).min(line.len());
        cx.out.stroke(&line[..upto], part >= 1.0, width, colour);
        tip = tip.or_else(|| line.get(upto.saturating_sub(1)).copied());
        start = *end;
    }
    tip
}

/// Immigrant Song's own: each word is cut into the dark letter by letter, stroke by
/// stroke in the order of the letters, chips flying from the chisel; the cut letters hold frost
/// that glints, and the word being sung blazes ice-white. The words to come stand dim.
pub(super) fn runes(cx: &mut Cx, phrase: usize) {
    super::rock::carry(cx, phrase, runes_line);
}

fn runes_line(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let laid = lay(cx, phrase, cx.face(), true, [(half.x * 1.5).min(1400.0), (half.y * 1.2).min(900.0), 1.14, 0.0]);
    let (ice, deep, sung, rest) = (rgb(cx.look.past), rgb(cx.look.depth), rgb(cx.look.sung), holo::mix(rgb(cx.look.past), rgb(cx.look.sung), 0.3));
    let on = |v: Vec2| mid + v * u;
    for (k, l) in laid.iter().enumerate() {
        let w = &score.words[l.j];
        let since = t - w.from;
        // (Each word eases down into its place, one after another as the line begins.)
        let come = ((t - p.from + 0.12 - 0.035 * k as f32) / 0.2).clamp(0.0, 1.0).max(if since > -0.1 { 1.0 } else { 0.0 });
        if come <= 0.0 {
            continue;
        }
        let sung_now = since >= 0.0;
        let heat = if !sung_now { 0.0 } else if t < w.to + 0.1 { 1.0 } else { (-(t - w.to - 0.1) / 0.7).exp() };
        let size = l.size;
        let at = l.at + vec2(0.0, -24.0 * (1.0 - come).powi(3));
        let [up, down] = l.text.reach();
        let a = come * fade;
        if !sung_now {
            // (The word to come: its letters only marked on the blank.)
            let onto = |v: Vec2| Some(on(at + v * size));
            cx.out.word(&l.text, size * u, holo::a(rest, 0.5 * a), Blur::None, &|_, _| Some(STILL), &onto);
            continue;
        }
        let n = l.text.letters.len().max(1);
        let span = ((w.to - w.from) * 0.75).clamp(0.12, 0.34);
        let len = (span * 2.0 / n as f32).max(0.07);
        let cut_of = |i: usize| ((since - span * i as f32 / n as f32) / len).clamp(0.0, 1.0);
        let colour = holo::mix(rest, sung, heat);
        let onto = |v: Vec2| Some(on(at + v * size));
        // (The recess casts a shadow; the cut letter is filled once its edge is traced.)
        let sunk = |v: Vec2| Some(on(at + (v + vec2(0.025, 0.03)) * size));
        cx.out.word(&l.text, size * u, holo::a(Color32::BLACK, 0.55 * fade), Blur::None, &|l, _| Some(cut_of(l.i)).filter(|c| *c > 0.5).map(|c| Pose { alpha: smooth((c - 0.5) * 2.0), ..STILL }), &sunk);
        // (Ice, lighter at the top and deeper at the foot.)
        let (top, low) = (holo::mix(colour, Color32::WHITE, 0.4 + 0.3 * heat), holo::mix(colour, deep, 0.4 * (1.0 - heat)));
        cx.out.shade = Some(Box::new(move |v: Vec2| holo::mix(top, low, ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0))));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, fade), Blur::None, &|l, _| Some(cut_of(l.i)).filter(|c| *c > 0.4).map(|c| Pose { alpha: smooth((c - 0.4) / 0.6), ..STILL }), &onto);
        cx.out.shade = None;
        for (i, (shape, lat)) in l.text.letters.iter().enumerate() {
            let s = since - span * i as f32 / n as f32;
            let cutting = cut_of(i);
            if cutting <= 0.0 {
                continue;
            }
            let pos = |v: Vec2| on(at + (*lat + v) * size);
            let edge_colour = holo::mix(holo::mix(ice, Color32::WHITE, 0.55), Color32::WHITE, heat);
            let tip = trace(cx, shape, cutting, (1.1 + 0.9 * heat) * u, holo::a(edge_colour, (0.55 + 0.45 * heat) * fade), &pos);
            if let (Some(tip), true) = (tip, cutting < 1.0) {
                cx.out.haze(holo::a(sung, 0.5 * fade), &|x| haze_ring(tip, (5.0 + 20.0 * x) * u));
                cx.out.fill(&sparkle(tip, 13.0 * u), holo::a(Color32::WHITE, fade));
            }
            // (Chips of ice thrown from the letter as it is cut.)
            for q in 0..4 {
                let life = (s - 0.02) / (0.22 + 0.2 * rnd(l.j * 9 + i, 90 + q));
                if !(0.0..1.0).contains(&life) {
                    continue;
                }
                let way = Vec2::angled(-FRAC_PI_2 + (rnd(l.j * 9 + i, 94 + q) - 0.5) * 2.6) * (140.0 + 260.0 * rnd(i, 98 + q));
                let from = at + (*lat + shape.mid) * size;
                let pos = |q: f32| from + way * q + vec2(0.0, 520.0 * q * q);
                cx.out.fill(&rod(on(pos((life * 0.35 - 0.03).max(0.0))), on(pos(life * 0.35)), (3.4 * (1.0 - life) + 0.8) * u), holo::a(sung, (1.0 - life) * fade));
            }
            // (Frost in the cuts: a glint that comes and goes.)
            if cutting >= 1.0 && rnd(l.j * 9 + i, 99) < 0.6 {
                let glint = (t * 0.9 + rnd(l.j * 9 + i, 100) * TAU).sin().max(0.0).powi(8);
                let pts = &shape.cut(0.006).points;
                if glint > 0.04 && !pts.is_empty() {
                    let spot = pos(pts[(rnd(l.j * 9 + i, 101) * pts.len() as f32) as usize % pts.len()]);
                    cx.out.fill(&sparkle(spot, (0.04 + 0.05 * glint) * size * u), holo::a(Color32::WHITE, glint * fade));
                }
            }
        }
    }
}

/// How hard the song is going now, as the northern lights follow it: how loud it plays (the
/// intro builds, the outro dies away), how deep in a chorus, and how far in a long solo.
fn mood(cx: &Cx) -> (f32, f32, f32) {
    let (t, phrases) = (cx.t, &cx.score.phrases);
    let (Some(first), Some(last)) = (phrases.first(), phrases.last()) else { return (0.5, 0.0, 0.0) };
    let chorus = phrases.iter().filter(|p| p.chorus).map(|p| smooth((t - p.from + 0.5) / 1.0) * smooth((p.until + 1.5 - t) / 1.5)).fold(0.0, f32::max);
    let solo = phrases.windows(2).filter(|w| w[1].from - w[0].until > 6.0).map(|w| smooth((t - w[0].until) / 1.2) * smooth((w[1].from - t) / 1.2)).fold(0.0, f32::max);
    let power = (0.3 + 0.7 * smooth(t / first.from.max(1.0))) * smooth((last.until + 6.0 - t) / 6.0).max(0.12);
    (power, chorus, solo)
}

/// One curtain of light hanging across the sky: its foot a wavy line, its rays standing up from it
/// and rising with the bands, from the green of its foot to the violet at its top.
fn curtain(cx: &mut Cx, k: usize, power: f32) {
    // (The lights drift at a quarter of the clock's pace.)
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t * 0.25);
    let [green, violet, ice] = cx.look.glow.map(rgb);
    let (kf, top) = (k as f32, -half.y);
    cx.out.net(96, 7, &|a, b| {
        let x = (a * 2.0 - 1.0) * half.x * 1.1;
        let foot = top * (0.34 + 0.16 * kf) + 46.0 * (a * 3.1 + t * 0.35 + kf * 2.0).sin() + 22.0 * (a * 8.0 - t * 0.8 + kf).sin();
        let ray = (0.5 + 0.5 * (a * 150.0 + kf * 3.0 + 2.2 * (t * 0.6 + a * 5.0).sin()).sin()).powf(1.6) * (0.55 + 0.45 * (a * 23.0 - t * 0.5 + kf * 5.0).sin());
        let tall = half.y * (0.46 + 0.14 * (a * 6.0 + t * 0.15 + kf * 1.7).sin()) * (0.55 + 0.45 * ray);
        let sway = 40.0 * b * (a * 5.0 + t * 0.9 + kf).sin();
        let colour = holo::mix(holo::mix(green, ice, 0.25 * ray), violet, b.powf(0.8));
        let alpha = power * (0.25 + 1.1 * ray) * (1.0 - b).powf(1.4) * (0.4 + 0.5 * smooth(1.0 - b * 4.0)) * 0.65;
        (mid + vec2(x + sway, foot - b * tall) * u, holo::a(colour, alpha.min(0.5)))
    });
}

/// A longship as black against the glow behind it, its square sail rimmed in ice, standing `at`
/// the water (units), `sc` times a hundred units long.
fn longship(cx: &mut Cx, at: Vec2, sc: f32, tilt: f32) {
    let (mid, u) = (cx.mid, cx.u);
    let rim = rgb(cx.look.mark);
    let turn = Rot2::from_angle(tilt);
    let on = |x: f32, y: f32| mid + (at + turn * vec2(x, y) * sc) * u;
    let hull: Vec<Pos2> = [(-106.0, -36.0), (-98.0, -12.0), (-62.0, 6.0), (0.0, 12.0), (64.0, 6.0), (100.0, -14.0), (110.0, -44.0), (104.0, -48.0), (96.0, -22.0), (60.0, -5.0), (0.0, -3.0), (-60.0, -5.0), (-92.0, -20.0), (-100.0, -38.0)].map(|(x, y)| on(x, y)).to_vec();
    let sail: Vec<Pos2> = [(-50.0, -112.0), (50.0, -112.0), (46.0, -44.0), (0.0, -40.0), (-46.0, -44.0)].map(|(x, y)| on(x, y)).to_vec();
    cx.out.fill(&sail, holo::a(Color32::BLACK, 0.92));
    for s in 0..5 {
        let x = -40.0 + 20.0 * s as f32;
        cx.out.stroke(&[on(x, -112.0), on(x * 0.92, -44.0)], false, 1.4 * u, holo::a(rim, 0.22));
    }
    cx.out.stroke(&sail, true, 1.3 * u, holo::a(rim, 0.55));
    cx.out.fill(&rod(on(0.0, -4.0), on(0.0, -122.0), 3.0 * sc * 1.2 * u), holo::a(Color32::BLACK, 0.95));
    cx.out.fill(&rod(on(-54.0, -112.0), on(54.0, -112.0), 3.0 * sc * 1.2 * u), holo::a(Color32::BLACK, 0.95));
    cx.out.fill(&hull, holo::a(Color32::BLACK, 0.95));
    cx.out.stroke(&hull, true, 1.3 * u, holo::a(rim, 0.6));
    // (The round shields along the rail.)
    for s in 0..7 {
        let x = -66.0 + 22.0 * s as f32;
        cx.out.stroke(&circle(on(x, -8.0), 6.0 * sc * u), true, 1.0 * u, holo::a(rim, 0.45));
    }
}

/// Elder Futhark strokes, each glyph a few lines in a box a unit wide and a unit high about its
/// middle (x across, y down): the rune of wealth, the aurochs, the giant, the god, the ride, the
/// torch, the gift, joy, hail, need, ice, the year.
const GLYPHS: [&[&[(f32, f32)]]; 12] = [
    &[&[(-0.3, 0.5), (-0.3, -0.5), (0.3, -0.1)], &[(-0.3, 0.0), (0.3, -0.5)]],
    &[&[(-0.3, 0.5), (-0.3, -0.5), (0.3, 0.0), (0.3, 0.5)]],
    &[&[(-0.3, -0.5), (-0.3, 0.5)], &[(-0.3, -0.25), (0.3, 0.0), (-0.3, 0.25)]],
    &[&[(-0.3, -0.5), (-0.3, 0.5)], &[(-0.3, -0.3), (0.3, 0.0)], &[(-0.3, 0.0), (0.3, 0.3)]],
    &[&[(-0.3, -0.5), (-0.3, 0.5)], &[(-0.3, -0.5), (0.3, -0.2), (-0.3, 0.1), (0.3, 0.5)]],
    &[&[(0.3, -0.4), (-0.3, 0.0), (0.3, 0.4)]],
    &[&[(-0.3, -0.4), (0.3, 0.4)], &[(0.3, -0.4), (-0.3, 0.4)]],
    &[&[(-0.3, -0.5), (-0.3, 0.5)], &[(-0.3, -0.5), (0.3, -0.25), (-0.3, 0.0)]],
    &[&[(-0.3, -0.5), (-0.3, 0.5)], &[(0.3, -0.5), (0.3, 0.5)], &[(-0.3, -0.15), (0.3, 0.15)]],
    &[&[(0.0, -0.5), (0.0, 0.5)], &[(-0.3, -0.2), (0.3, 0.2)]],
    &[&[(0.0, -0.5), (0.0, 0.5)]],
    &[&[(-0.3, -0.4), (0.0, 0.0), (-0.3, 0.4)], &[(0.3, -0.4), (0.0, 0.0), (0.3, 0.4)]],
];

/// Curtains of northern lights over a dark sea, ice floes, a longship, snow: the lights rise
/// in a chorus and fan out above the whole sky in a long solo.
pub(super) fn aurora(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let (power, chorus, solo) = mood(cx);
    let [green, violet, ice] = cx.look.glow.map(rgb);
    let star = rgb(cx.look.sung);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let hor = half.y * 0.76;
    let sc = (half.x.min(half.y * 1.3) / 900.0).clamp(0.3, 1.0) * 1.7;
    let lights = power * (0.55 + 0.3 * chorus + 0.15 * solo);
    cx.ground(rgb(cx.look.ground));
    // (Stars, faint and twinkling, high above.)
    for s in 0..34 {
        let (x, y) = ((rnd(s, 1) * 2.0 - 1.0) * half.x, -half.y * (0.15 + 0.82 * rnd(s, 2)));
        let tw = 0.5 + 0.5 * (t * (0.8 + rnd(s, 3)) + rnd(s, 4) * TAU).sin();
        cx.out.fill(&haze_ring(on(x, y), (1.2 + 1.4 * rnd(s, 5)) * u), holo::a(star, 0.3 * tw * power));
    }
    // (The lights: the curtains, one more in a chorus and two in a solo, and the fan of rays above.)
    for k in 0..5 {
        let k_power = lights * match k { 0 | 1 => 1.0, 2 => smooth(chorus.max(solo)), _ => smooth(solo) };
        if k_power > 0.001 { curtain(cx, k, k_power); }
    }
    if solo > 0.01 {
        let top = on(0.0, -half.y * 1.05);
        for s in 0..16 {
            let a = PI * (0.12 + 0.76 * s as f32 / 15.0) + 0.1 * (t * 0.12 + s as f32).sin();
            let (dir, reach) = (Vec2::angled(a), half.y * (1.3 + 0.1 * (t * 0.2 + s as f32).sin()));
            cx.out.net(2, 5, &|x, y| {
                let side = vec2(-dir.y, dir.x) * (x - 0.5) * (14.0 + 90.0 * y) * u;
                (top + dir * reach * y * u + side, holo::a(holo::mix(violet, green, y), solo * 0.3 * (1.0 - y).powi(2) * 0.8))
            });
        }
    }
    // The fjord narrows around the ship. A bright rim of ice picks out the far cliffs.
    for side in [-1.0, 1.0] {
        for ridge in 0..3 {
            let n = ridge as f32;
            let top = |x: f32| {
                let edge = (0.31 + 0.14 * n + x * (0.69 - 0.14 * n)) * half.x;
                let height = (0.82 - 0.13 * n) * x * (0.76 + 0.24 * rnd((x * 32.0) as usize, 9 + ridge));
                vec2(side * edge, hor - half.y * height)
            };
            cx.out.net(33, 3, &|x, y| {
                let v = top(x);
                (on(v.x, mix(v.y, hor, y)), holo::a(holo::mix(rgb(cx.look.depth), ice, 0.18 * (1.0 - y) / (n + 1.0)), 0.9))
            });
            let edge = std::array::from_fn::<_, 33, _>(|i| mid + top(i as f32 / 32.0) * u);
            cx.out.stroke(&edge, false, 2.4 * u, holo::a(ice, 0.33 + 0.46 * lights));
        }
    }
    // (The glow along the horizon, and the black sea under it with the lights lying on it.)
    cx.out.haze(holo::a(green, 0.2 * lights), &|x| ellipse(on(0.0, hor), vec2(half.x * (0.8 + 0.4 * x), 80.0 * (0.5 + 0.9 * x)) * u, 24));
    cx.out.net(2, 4, &|a, y| (on((a * 2.0 - 1.0) * half.x * 1.1, hor + y * (half.y - hor + 20.0)), holo::a(holo::mix(green, violet, y), 0.1 * lights * (1.0 - y))));
    for s in 0..14 {
        let x = (s as f32 / 13.0 * 2.0 - 1.0) * half.x * 1.05 + 14.0 * (t * 0.9 + s as f32 * 2.0).sin();
        let len = (half.y - hor) * (0.8 + 0.2 * (t * 0.3 + s as f32 * 0.9).sin());
        let wide = 5.0 + 9.0 * rnd(s, 7);
        let colour = if s % 3 == 0 { violet } else { green };
        cx.out.net(2, 5, &|a, b| (on(x + (a - 0.5) * wide * (1.0 + b) + 3.0 * (b * 5.0 + t * 1.5 + s as f32).sin(), hor + 6.0 + b * len), holo::a(colour, 0.22 * lights * (1.0 - b) * (0.5 + 0.5 * (t * 1.7 + s as f32).sin().abs()))));
    }
    // (Runes carved low in the frame, still: a row of straight strokes, dark in the cut with a pale edge.)
    for (k, glyph) in GLYPHS.iter().enumerate() {
        let x = (k as f32 / (GLYPHS.len() - 1) as f32 * 2.0 - 1.0) * half.x * 0.62;
        let size = 22.0 * sc.max(1.0);
        for (colour, by, width) in [(holo::a(Color32::BLACK, 0.5), vec2(1.5, 2.0), 3.4), (holo::a(ice, 0.4), Vec2::ZERO, 2.0)] {
            for line in glyph.iter() {
                let pts: Vec<Pos2> = line.iter().map(|(gx, gy)| on(x + by.x + gx * size, half.y * 0.85 + by.y + gy * size * 1.5)).collect();
                cx.out.stroke(&pts, false, width * u, colour);
            }
        }
    }
    // (Floes of ice drifting by, lit along their tops.)
    for s in 0..6 {
        let span = 2.0 * half.x + 400.0;
        let x = (rnd(s, 8) * span + t * (4.0 + 3.0 * rnd(s, 9))).rem_euclid(span) - half.x - 200.0;
        let y = hor + 12.0 + (half.y - hor) * 0.7 * rnd(s, 10) + 3.0 * (t * 0.8 + s as f32).sin();
        let (w, h) = ((50.0 + 70.0 * rnd(s, 11)) * sc, (9.0 + 8.0 * rnd(s, 12)) * sc);
        let floe: Vec<Pos2> = [(-1.0, 0.0), (-0.6, -1.0), (0.1, -1.25), (0.7, -0.6), (1.0, 0.0), (0.5, 0.4), (-0.5, 0.35)].map(|(a, b)| on(x + a * w, y + b * h)).to_vec();
        cx.out.fill(&floe, holo::a(holo::mix(rgb(cx.look.depth), ice, 0.3), 0.55));
        cx.out.stroke(&floe[..5], false, 1.2 * u, holo::a(ice, 0.55 * (0.6 + 0.6 * lights)));
    }
    // (The longship, sailing on for the whole song, rising and falling on the swell.)
    let span = 2.0 * half.x + 600.0;
    let x = (t * 15.0 + 0.45 * span).rem_euclid(span) - half.x - 300.0;
    let swell = 6.0 * sc * (t * 0.8).sin() * (0.7 + 0.8 * chorus);
    cx.out.haze(holo::a(ice, 0.26 * lights), &|q| ellipse(on(x, hor - 40.0 * sc), vec2(200.0 * sc * (0.8 + 0.5 * q), 90.0 * sc * (0.6 + q)) * u, 20));
    longship(cx, vec2(x, hor + swell), sc * 0.6, 0.035 * (t * 0.6).sin());
    // (Snow drifting across in two depths, blown harder in a chorus.)
    for s in 0..32 {
        let near = rnd(s, 13) < 0.35;
        let (fall, drift) = if near { (36.0 + 20.0 * rnd(s, 14), 20.0) } else { (16.0 + 10.0 * rnd(s, 14), 8.0) };
        let x = ((rnd(s, 15) - t * drift / (2.3 * half.x)).rem_euclid(1.0) * 2.0 - 1.0) * half.x * 1.15 + 18.0 * (t * 0.7 + s as f32).sin() * (1.0 + chorus);
        let y = ((rnd(s, 16) + t * fall / (2.2 * half.y)).rem_euclid(1.0) * 2.0 - 1.0) * half.y * 1.05;
        let r = if near { 2.6 + 1.8 * rnd(s, 17) } else { 1.2 + 0.9 * rnd(s, 17) };
        cx.out.fill(&haze_ring(on(x, y), r * u), holo::a(star, if near { 0.5 } else { 0.3 } * power.max(0.3) * (0.3 + 0.7 * smooth((x.abs() / half.x - 0.25) / 0.5))));
    }
}
