//! Welcome to the Jungle's own show (`party_shows`): its style and what stands behind it.

use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

/// A word of a phrase laid out with the others: which word of the song it is, its letters, where
/// its middle stands (units) and how large it is.
pub(super) struct Laid {
    pub(super) j: usize,
    pub(super) text: Rc<Text>,
    pub(super) at: Vec2,
    pub(super) size: f32,
}

/// The words of `phrase` in capitals as a block at most `wide` by `high` about the middle, its
/// rows `lead` of their size apart.
pub(super) fn laid(cx: &Cx, phrase: usize, face: Face, [wide, high, lead]: [f32; 3]) -> Vec<Laid> {
    let p = &cx.score.phrases[phrase];
    let said: Vec<String> = cx.score.words[p.first..p.first + p.n].iter().map(|w| w.text.to_uppercase()).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let mut out = Vec::with_capacity(words.len());
    for (range, size, dy) in block(face, &words, wide, high, lead) {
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

/// How lit the night is now (0-1): it builds through the intro, stands high in the chorus and in
/// a long solo, and winds down after the last line. (Averaged over the last second, so a change
/// of part is a rise, not a jump.)
pub(super) fn energy(cx: &Cx) -> f32 {
    let at = |t: f32| match cx.score.part(t) {
        Part::Intro { left } => 0.3 + 0.3 * (1.0 - (left / 8.0).min(1.0)),
        Part::Verse => 0.62,
        Part::Chorus => 1.0,
        Part::Break { long, .. } => if long > 6.0 { 1.0 } else { 0.66 },
        Part::Outro { since } => 0.1 + 0.45 * (1.0 - smooth(since / 8.0)),
    };
    (0..6).map(|k| at(cx.t - 0.2 * k as f32)).sum::<f32>() / 6.0
}

/// A vine along `path` (units) grown as far as `grown` (0-1 of it): a ribbon thinning to its tip,
/// which curls, and leaves that unfurl along it as it passes. `width` is the ribbon's, `leaf` a
/// leaf's length; `seed` tells it which way it curls and which side its first leaf is on.
fn vine(cx: &mut Cx, path: &[Vec2], grown: f32, [width, leaf]: [f32; 2], seed: usize) {
    let (mid, u, t, fade) = (cx.mid, cx.u, cx.t, cx.fade);
    let n = path.len();
    let front = grown.clamp(0.0, 1.0) * (n - 1) as f32;
    if front < 0.6 {
        return;
    }
    let k = (front as usize).min(n - 2);
    let mut pts: Vec<Vec2> = path[..=k].to_vec();
    pts.push(path[k] + (path[k + 1] - path[k]) * (front - k as f32));
    // (The tip curls over: a spiral to one side, growing as the vine does.)
    let grow = smooth(front / 5.0);
    let (tip, way) = (pts[pts.len() - 1], (pts[pts.len() - 1] - pts[pts.len() - 2]).normalized());
    let spin = if seed % 2 == 0 { 1.0 } else { -1.0 };
    let r0 = leaf * 0.4 * grow;
    let heart = tip + vec2(-way.y, way.x) * spin * r0;
    let a0 = (tip - heart).angle();
    let curl = 14;
    pts.extend((1..=curl).map(|m| m as f32 / curl as f32).map(|f| heart + Vec2::angled(a0 + spin * f * TAU * 1.05) * r0 * (1.0 - 0.8 * f)));
    // (The ribbon: thick at its root, a soft edge to each side.)
    let m = pts.len();
    let (green, body) = (rgb(cx.look.glow[0]), holo::mix(rgb(cx.look.depth), rgb(cx.look.glow[0]), 0.34));
    let thick = |i: usize| width * (1.0 - 0.8 * (i.min(n) as f32 / n as f32)) * (1.0 - 0.45 * (i.saturating_sub(m - curl - 1)) as f32 / curl as f32);
    cx.out.net(3, m, &|a, b| {
        let i = (b * (m - 1) as f32).round() as usize;
        let (before, after) = (pts[i.saturating_sub(1)], pts[(i + 1).min(m - 1)]);
        let dir = (after - before).normalized();
        let side = a * 2.0 - 1.0;
        (mid + (pts[i] + vec2(-dir.y, dir.x) * side * thick(i) * 1.5) * u, holo::a(body, (1.0 - side.abs()).powf(0.8) * 0.8 * fade))
    });
    // (And a neon filament down its middle.)
    let line: Vec<Pos2> = pts.iter().map(|v| mid + *v * u).collect();
    cx.out.stroke(&line, false, (width * 0.35).max(1.6) * u, holo::a(holo::mix(green, Color32::WHITE, 0.3), 0.6 * fade));
    // (A leaf every fourth point, alternating sides, unfurling once the front has passed.)
    for i in (3..=k).step_by(4) {
        let born = smooth((front - i as f32) / 7.0);
        if born < 0.03 {
            continue;
        }
        let side = if (i / 4 + seed) % 2 == 0 { 1.0 } else { -1.0 };
        let tangent = (pts[i + 1] - pts[i - 1]).normalized();
        let ang = tangent.angle() + side * (1.45 - 0.7 * born) + 0.2 * (t * 0.5 + i as f32 * 0.9 + seed as f32).sin();
        let (dir, long) = (Vec2::angled(ang), leaf * (0.6 + 0.4 * rnd(seed * 97 + i, 9)) * born);
        let normal = vec2(-dir.y, dir.x);
        let wide = |f: f32| long * 0.3 * (PI * f).sin().abs().powf(0.8);
        let at = |f: f32, s: f32| mid + (pts[i] + dir * long * f + normal * wide(f) * s) * u;
        let lens: Vec<Pos2> = (0..=6).map(|q| at(q as f32 / 6.0, 1.0)).chain((1..6).rev().map(|q| at(q as f32 / 6.0, -1.0))).collect();
        let tone = holo::mix(rgb(cx.look.depth), green, 0.6 + 0.35 * rnd(seed * 31 + i, 8));
        cx.out.fill(&lens, holo::a(tone, 0.62 * fade));
        cx.out.stroke(&[at(0.0, 0.0), at(0.9, 0.0)], false, 1.2 * u, holo::a(green, 0.5 * fade));
    }
}

/// The words stand on the night, the ones to come in a dim lime (readable, in their own size),
/// the sung one in full lime with a soft glow behind it, those before it a little dimmer. A word
/// takes its one colour over a third of a second. The vines stay at the edges (`jungle`).
pub(super) fn vines(cx: &mut Cx, phrase: usize) {
    // (A line comes in over a third of a second, so a new line is drawn in, not switched on.)
    cx.fade *= smooth((cx.t - cx.score.phrases[phrase].from) / 0.3);
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let words = laid(cx, phrase, cx.face(), [(half.x * 1.6).min(1500.0), half.y * 1.15, 1.16]);
    let (bright, ground) = (cx.bright(), rgb(cx.look.ground));
    let [sung, glow] = [cx.look.sung, cx.look.glow[1]].map(rgb);
    for l in &words {
        let (w, at, size) = (&score.words[l.j], l.at, l.size);
        let since = t - w.from;
        let [up, down] = l.text.reach();
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        // (Dim lime while it waits, full while it is sung, a little dimmer afterwards.)
        let lit = smooth(since / 0.3);
        let done = smooth((t - w.to) / 0.5);
        let colour = holo::mix(ground, sung, 0.42 + 0.58 * lit - 0.25 * done);
        if lit > 0.0 && done < 1.0 && !bright {
            let round = vec2(l.text.width * size / 2.0 + 0.5 * size, (up + down) * size / 2.0 + 0.35 * size) * u;
            cx.out.haze(holo::a(glow, 0.3 * lit * (1.0 - done) * fade), &|x| ellipse(mid + at * u, round * (0.7 + 0.6 * x), 24));
        }
        cx.out.outline(&l.text, size * u, holo::a(ground, 0.85 * lit * fade), 0.12 * size * u, 1.0, &onto);
        cx.out.word(&l.text, size * u, holo::a(colour, fade), Blur::None, &|_, _| Some(STILL), &onto);
    }
}

/// A frond from `base` (units) along `ang`, curving by `bend` over `len`, its leaflets in two
/// rows: they are filled in `body`, its rib drawn in `rim`.
fn frond(cx: &mut Cx, base: Vec2, [ang, bend, len]: [f32; 3], body: Color32, rim: Color32) {
    const N: usize = 13;
    let (mid, u) = (cx.mid, cx.u);
    let (step, mut at) = (len / N as f32, base);
    let mut rib = vec![mid + base * u];
    for i in 1..=N {
        let s = i as f32 / N as f32;
        let a = ang + bend * s;
        at += Vec2::angled(a) * step;
        rib.push(mid + at * u);
        if i < 2 {
            continue;
        }
        let long = len * 0.24 * (1.0 - 0.7 * s);
        for side in [-1.0f32, 1.0] {
            let dir = Vec2::angled(a + side * (1.1 - 0.4 * s));
            let normal = vec2(-dir.y, dir.x);
            cx.out.fill(&[at, at + dir * long * 0.45 + normal * long * 0.15, at + dir * long, at + dir * long * 0.45 - normal * long * 0.15].map(|v| mid + v * u), body);
        }
    }
    if rim.a() > 0 {
        cx.out.stroke(&rib, false, 2.0 * u, rim);
    }
}

/// Welcome to the Jungle's own: the screen's edges are jungle at night, fronds in two layers
/// swaying slowly over a green and pink glow, ferns along the bottom, and vines growing in along
/// the corners and the sides, all outside where the words stand.
pub(super) fn jungle(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let [green, pink, _] = cx.look.glow.map(rgb);
    let (leaf, rim, ground) = (rgb(cx.look.depth), green, rgb(cx.look.ground));
    let e = energy(cx);
    // (The glow behind the canopy, so the fronds read as shapes against light.)
    for sx in [-1.0f32, 1.0] {
        cx.out.net(2, 3, &|a, b| (on(vec2(sx * half.x * mix(1.05, 0.5, a), mix(-half.y, half.y, b))), holo::a(holo::mix(green, pink, smooth(b * 1.3 - 0.2)), (1.0 - a) * (0.06 + 0.1 * e))));
    }
    cx.out.net(3, 2, &|a, b| (on(vec2(mix(-half.x, half.x, a), mix(-half.y * 1.05, -half.y * 0.55, b))), holo::a(green, (1.0 - b) * (0.05 + 0.08 * e))));
    cx.out.haze(holo::a(pink, 0.14 * e + 0.04 * (0.5 + 0.5 * (t * 0.3).sin())), &|x| ellipse(on(vec2(0.0, half.y)), vec2(half.x * (0.5 + 0.5 * x), 300.0 * (0.5 + 0.8 * x)) * u, 24));
    // (Back fronds: pale, large, lit green.)
    let corners = [(-1.0f32, -1.0f32, 1.0f32), (1.0, -1.0, 1.0), (-1.0, 1.0, 0.62), (1.0, 1.0, 0.62)];
    let reach = (half.x * 0.5).clamp(300.0, 800.0);
    let fronds = |cx: &mut Cx, layer: usize, body: Color32, edge: Color32| {
        for (c, (sx, sy, scale)) in corners.iter().enumerate() {
            for (f, a) in [0.3f32, 0.75, 1.2].into_iter().enumerate() {
                let k = c * 3 + f + layer * 12;
                let sway = (0.06 + 0.05 * e) * (t * 0.9 + k as f32 * 1.3).sin() + 0.02 * layer as f32;
                let dir = vec2(-sx * (a + sway * sy).cos(), -sy * (a + sway * sy).sin());
                let len = reach * scale * (1.15 - 0.3 * layer as f32) * (1.0 - 0.15 * f as f32);
                frond(cx, vec2(sx * half.x * 1.04, sy * half.y * 1.04), [dir.y.atan2(dir.x), -sx * 0.9, len], body, edge);
            }
        }
        // (Low ferns along the bottom, standing up under where the words are never set.)
        for i in 0..9 {
            let x = (i as f32 / 4.0 - 1.0) * half.x;
            let sway = 0.05 * (t * 0.7 + i as f32 * 1.9 + layer as f32).sin();
            let ang = -FRAC_PI_2 + (i as f32 - 4.0) * 0.07 + sway + 0.15 * (rnd(i, 61 + layer as u32) - 0.5);
            frond(cx, vec2(x, half.y * 1.04), [ang, 0.5 * (rnd(i, 62) - 0.5), half.y * (0.2 + 0.12 * rnd(i, 63)) * (1.0 - 0.25 * layer as f32)], body, edge);
        }
    };
    fronds(cx, 0, holo::a(holo::mix(leaf, green, 0.35), 0.3), holo::a(rim, 0.16));
    // (Vines grown in over the first seconds of the song: along the top and bottom from each
    // corner and down each side, kept to the edges.)
    let grown = smooth(t / 5.0);
    let long = (half.x * 0.36).clamp(150.0, 600.0);
    for c in 0..4usize {
        let (sx, sy) = (if c % 2 == 0 { -1.0 } else { 1.0 }, if c < 2 { -1.0 } else { 1.0 });
        let y0 = sy * half.y * (0.86 + 0.06 * rnd(c, 41));
        let path: Vec<Vec2> = (0..40).map(|k| k as f32 / 39.0).map(|s| vec2(sx * (half.x * 1.06 - long * s), y0 - sy * long * 0.1 * s + long * 0.08 * (s * TAU * 1.3 + c as f32).sin())).collect();
        vine(cx, &path, grown, [0.03 * long, 0.2 * long], c);
        // (The side vine: its leaves no longer than the margin allows.)
        let tall = half.y * 0.8;
        let side: Vec<Vec2> = (0..40).map(|k| k as f32 / 39.0).map(|s| vec2(sx * (half.x * 0.975 + 0.012 * tall * (s * TAU * 1.5 + c as f32).sin()), sy * (half.y * 1.04 - tall * s))).collect();
        vine(cx, &side, grown, [0.02 * tall, (0.2 * tall).min(half.x * 0.09)], c + 4);
    }
    // (Front fronds: dark, near, edged by the glow behind them.)
    fronds(cx, 1, holo::a(holo::mix(ground, leaf, 0.12), 0.94), holo::a(rim, 0.34));
}
