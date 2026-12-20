//! The party lyrics' styles that go round: Orbit, Tunnel, Spiral and Kaleidoscope.

use super::super::draw::haze_ring;
use super::*;
use std::f32::consts::TAU;

/// The phrase on a ring that turns about a small sun, the sung word always in front.
pub(super) fn orbit(cx: &mut Cx, phrase: usize) {
    const FAR: f32 = 1450.0;
    cx.shutter = QUICK;
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let face = cx.face();
    let radius = 620.0f32.min(cx.half.x * 0.74);
    let words = p.first..p.first + p.n;
    let widths: Vec<f32> = words.clone().map(|j| text(face, &score.words[j].text).width + 0.55).collect();
    let (total, widest) = (widths.iter().sum::<f32>(), widths.iter().copied().fold(0.1, f32::max));
    let size = (TAU * radius / total).min(275.0).min(radius * 1.45 / widest);
    let mut at = 0.0;
    let spots: Vec<f32> = widths.iter().map(|w| { at += w; (at - w / 2.0) * size / radius }).collect();
    // (As often round the ring as it has room for; only the first of them is sung.)
    let laps = ((TAU * radius / (total * size)) as usize).clamp(1, 4);
    let tip = 0.27 + 0.05 * (t * 0.7).sin();
    // (Higher where a letter of the sung word would hang off the screen.)
    let down = words.clone().map(|j| text(face, &score.words[j].text).reach()[1]).fold(0.0, f32::max);
    let lift = seen([0.0, down * size, -radius], [0.0, 0.32], FAR).map_or(0.0, |(low, _)| low.y + 25.0 - cx.half.y).max(70.0);
    let (sung, past, next, ground) = (rgb(look.sung), rgb(look.past), rgb(look.next), rgb(look.ground));
    for back in [true, false] {
        for lap in 0..laps {
            for j in words.clone() {
                let k = j - p.first;
                let angle = move |t: f32, spots: &[f32]| spots[k] - front(spots, t, p, score, word) + lap as f32 * TAU / laps as f32;
                let now = angle(t, &spots);
                if (now.cos() < 0.0) != back {
                    continue;
                }
                let near = 0.5 + 0.5 * now.cos();
                let colour = if lap > 0 { past } else if j == word { sung } else if j < word { past } else { next };
                let colour = holo::mix(holo::mix(ground, colour, 0.3), colour, smooth(near * 1.1));
                let alpha = if lap > 0 { 0.5 } else if j > word { 0.6 } else { 1.0 };
                let set = Set { own: (lap == 0 && j == word).then_some(j), ..Set::plain(&score.words[j].text, face) };
                cx.show(&set, |t| {
                    let at = angle(t, &spots);
                    let way: Way = Box::new(move |v| {
                        let a = at + v.x * size / radius;
                        seen([radius * a.sin(), v.y * size, -radius * a.cos()], [0.0, tip], FAR).map(|(at, _)| at - vec2(0.0, lift))
                    });
                    Some(Stand { size, way, colour, alpha })
                });
            }
        }
        if back {
            // (The sun, a little larger at every beat.)
            let sun = cx.on(vec2(0.0, -lift));
            let (u, kick, fade) = (cx.u, cx.kick, cx.fade);
            cx.out.haze(holo::a(rgb(look.mark), 0.45 * fade), &|x| haze_ring(sun, (70.0 + (190.0 + 60.0 * kick) * x) * u));
            cx.out.fill(&circle(sun, (78.0 + 14.0 * kick) * u), holo::a(rgb(look.mark), fade));
        }
    }
}

/// Which angle of the ring is in front at `t`: it turns on with every word, and a little by itself.
fn front(spots: &[f32], t: f32, p: &crate::party_styles::Phrase, score: &Score, word: usize) -> f32 {
    spots[0] + (p.first + 1..=word).map(|j| (spots[j - p.first] - spots[j - p.first - 1]) * spring(t - score.words[j].from, 0.26, 0.84)).sum::<f32>() + 0.05 * (t - score.words[word].from).clamp(0.0, 1.5)
}

/// A tunnel whose rings are the phrase, rushing on with every word; the sung one in its middle.
pub(super) fn tunnel(cx: &mut Cx, phrase: usize) {
    const STEP: f32 = 1.3;
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let face = cx.face();
    let line = cx.said(p.first..p.first + p.n) + "  ";
    let text = text(face, &line);
    let times = (TAU / 0.175 / text.width).round().max(1.0);
    // (An em as a share of a ring's radius, so every ring holds the phrase as often.)
    let em = TAU / (times * text.width);
    let deep = t * 0.35 + 0.75 * flow(&score.words, t, 0, 0.3);
    let reach = cx.half.length() * 1.1;
    let (mid, u, fade) = (cx.mid, cx.u, cx.fade);
    // (The rings leave room for the sung word, however wide it is.)
    let size = |j: usize| cx.fit(&cx.word(j, false), 270.0, (cx.half.x * 1.2).min(980.0));
    let room = |j: usize| (cx.wide(&cx.word(j, false)) * size(j) / 2.0 + 5.0).max(215.0);
    let inner = mix(room(word.saturating_sub(1).max(p.first)), room(word), spring(t - score.words[word].from, 0.3, 1.0));
    for ring in 0..14 {
        let radius = 205.0 * STEP.powf(ring as f32 + deep.fract()) * (1.0 + 0.02 * cx.kick);
        if radius * (1.0 - em) > reach {
            break;
        }
        let own = ring as i64 - deep.floor() as i64;
        let side = if own.rem_euclid(2) == 0 { 1.0 } else { -1.0 };
        let turn = side * t * 0.2 + own.rem_euclid(97) as f32 * 0.7;
        let colour = rgb([look.past, look.third(), look.next][own.rem_euclid(3) as usize]);
        let alpha = smooth((radius - inner) / 170.0) * mix(0.9, 0.5, radius / reach) * fade;
        for time in 0..times as usize {
            cx.out.word(&text, radius * em * u, holo::a(colour, alpha), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + Vec2::angled(turn + (time as f32 * text.width + v.x) * em) * radius * (1.0 - v.y * em) * u));
        }
    }
    // (The last word flies on past the eye.)
    for j in word.saturating_sub(1).max(p.first)..=word {
        let (set, from) = (cx.word(j, false), score.words[j].from);
        let size = cx.fit(&set, 270.0, (cx.half.x * 1.2).min(980.0));
        let leaves = score.words.get(j + 1).filter(|_| j < word).map_or(f32::MAX, |w| w.from);
        cx.show(&set, |t| {
            let past = ((t - leaves) / 0.22).max(0.0);
            let near = mix(0.25, 1.0, spring(t - from, 0.26, 0.75)) * (1.0 + 3.2 * past * past);
            (past < 1.0).then(|| Stand { size: size * near, way: flat(Vec2::ZERO, size * near, 0.0), colour: rgb(look.sung), alpha: smooth((t - from) / 0.07) * (1.0 - past).powi(2) })
        });
    }
}

/// The words run along a spiral into its middle, the newest the largest, at its top.
pub(super) fn spiral(cx: &mut Cx, phrase: usize) {
    // (An em as a share of the radius, and how fast it draws in.)
    const EM: f32 = 0.43;
    const IN: f32 = 0.092;
    cx.shutter = QUICK;
    let (score, look) = (cx.score, *cx.look);
    let word = cx.own(phrase, 0).start;
    let (near, face) = (word.saturating_sub(16)..(word + 2).min(score.phrases[phrase].first + score.phrases[phrase].n), cx.face());
    // (Where the middle of each stands along it, in ems.)
    let mut at = 0.0;
    let spots: Vec<f32> = near.clone().map(|j| { let w = text(face, &score.words[j].text).width + 0.36; at += w; at - w / 2.0 }).collect();
    let first = near.start;
    // (As large as leaves the sung word on the screen, however far round it runs.)
    let room = |j: usize| {
        let round = EM * text(face, &score.words[j].text).width / 2.0;
        let fits = |a: f32| { let r = 1.17 * (-IN * a).exp(); ((cx.half.x - 20.0) / (r * a.sin()).abs().max(0.1)).min((cx.half.y - 20.0) / (0.31 - r * a.cos()).abs().max(0.1)) };
        (-6..=6).map(|i| fits(round * i as f32 / 6.0)).fold(545.0f32.min(cx.half.x * 0.86), f32::min)
    };
    let (before, now) = (room(word.max(first + 1) - 1), room(word));
    let head = |t: f32| spots[0] + (first + 1..=word).map(|j| (spots[j - first] - spots[j - first - 1]) * spring(t - score.words[j].from, 0.24, 0.85)).sum::<f32>();
    for j in near {
        let (spot, set) = (spots[j - first], cx.word(j, false));
        cx.show(&set, |t| {
            let (back, outer) = (head(t) - spot, mix(before, now, smooth((t - score.words[word].from) / 0.24)));
            let turn = 0.02 * (t * 0.9).sin();
            let way: Way = Box::new(move |v| {
                let a = EM * (back - v.x);
                (a > -2.6).then(|| vec2(0.0, 0.31 * outer) + Vec2::angled(turn - FRAC_PI_2 - a) * outer * (-IN * a).exp() * (1.0 - v.y * EM))
            });
            let a = EM * back;
            let colour = if j == word { rgb(look.sung) } else { holo::mix(rgb(look.past), rgb(look.depth), smooth(a / 9.0)) };
            let alpha = if j > word { 0.4 * (1.0 - smooth((-a - 1.0) / 1.2)) } else { mix(1.0, 0.25, smooth(a / 14.0)) };
            Some(Stand { size: EM * outer * (-IN * a).exp(), way, colour, alpha })
        });
    }
}

/// The sung word mirrored round and round, as in a kaleidoscope, and once upright in the middle.
pub(super) fn kaleidoscope(cx: &mut Cx, phrase: usize) {
    const WEDGES: usize = 10;
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let reach = cx.half.length();
    let beat = 1.0 + 0.05 * cx.kick;
    let widths: Vec<f32> = (p.first..=word).map(|j| text(cx.face(), &score.words[j].text).width).collect();
    let disc = |j: usize| ((widths[j - p.first] * 200.0).min(520.0) / 2.0 + 40.0).max(150.0);
    for j in word.saturating_sub(1).max(p.first)..=word {
        let (w, set) = (&score.words[j], Set::plain(&score.words[j].text, cx.face()));
        let gone = if j < word { (t - score.words[j + 1].from) / 0.3 } else { 0.0 };
        if gone >= 1.0 {
            continue;
        }
        let (come, wide) = (spring(t - w.from, 0.3, 0.8), cx.wide(&set).max(0.6));
        let grown = beat * mix(0.35, 1.0, come) * (1.0 + 1.1 * gone * gone);
        let alpha = smooth((t - w.from) / 0.08) * (1.0 - gone).powi(2);
        // (Crown by crown outwards, each the size its wedge has room for, turning the other way;
        // the second in lines alone.)
        let mut from = disc(j) + 30.0;
        for crown in 0..2 {
            let size = (0.62 * from).min(2.2 * from / wide).min(430.0);
            let side = if crown % 2 == 0 { 1.0 } else { -1.0 };
            for k in 0..WEDGES {
                let mirrored = if k % 2 == 0 { 1.0 } else { -1.0 };
                let turn = Rot2::from_angle((k as f32 + 0.5 * crown as f32) * TAU / WEDGES as f32 + side * 0.16 * t);
                let colour = [look.sung, look.third(), look.past][(k % 2 + crown) % 3];
                let start = from;
                let way = move |v: Vec2| turn * vec2(start + (v.x + wide / 2.0) * size, v.y * size * mirrored) * grown;
                if crown % 2 == 1 {
                    let (mid, u, colour) = (cx.mid, cx.u, holo::a(rgb(colour), 0.8 * alpha * cx.fade));
                    cx.out.outline(&text(set.face, set.text), size * grown * u, colour, 3.0 * u, 1.0, &|v| Some(mid + way(v) * u));
                } else {
                    cx.stamp(&set, Stand { size: size * grown, way: Box::new(move |v| Some(way(v))), colour: rgb(colour), alpha }, 1.0, Blur::None);
                }
            }
            from += wide * size + 30.0;
            if from > reach {
                break;
            }
        }
    }
    let set = cx.word(word, false);
    let (size, since) = (cx.fit(&set, 200.0, 520.0), t - score.words[word].from);
    let disc = mix(disc(word.saturating_sub(1).max(p.first)), disc(word), spring(since, 0.24, 0.8)) * beat;
    cx.out.fill(&circle(cx.mid, disc * cx.u), holo::a(rgb(look.ground), 0.94 * cx.fade));
    cx.out.stroke(&circle(cx.mid, disc * cx.u), true, 4.0 * cx.u, holo::a(rgb(look.mark), cx.fade));
    let size = size * mix(0.7, 1.0, spring(since, 0.22, 0.6));
    cx.stamp(&set, Stand { size, way: flat(Vec2::ZERO, size, 0.0), colour: rgb(look.sung), alpha: smooth(since / 0.06) }, 1.0, Blur::None);
}
