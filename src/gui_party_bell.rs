//! Hells Bells's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::haze_ring;
use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::TAU;
use std::rc::Rc;

/// A word of a phrase laid out with the others: which word of the song it is, its letters, where
/// its middle stands (units) and how large it is.
pub(super) struct Laid {
    pub j: usize,
    pub text: Rc<Text>,
    pub at: Vec2,
    pub size: f32,
}

/// The words of `phrase` in capitals as a block at most `wide` by `high` about `y`, its rows `lead`
/// of their size apart: as `block` lays them, or (`most` words a row at most) all as large.
pub(super) fn lay(cx: &Cx, phrase: usize, [wide, high, lead, y]: [f32; 4], most: Option<usize>) -> Vec<Laid> {
    let (p, face) = (&cx.score.phrases[phrase], cx.face());
    let said: Vec<String> = cx.score.words[p.first..p.first + p.n].iter().map(|w| w.text.to_uppercase()).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let mut out = Vec::with_capacity(words.len());
    let rows = match most {
        None => block(face, &words, wide, high, lead),
        Some(most) => {
            let (n, count) = (words.len(), words.len().div_ceil(most));
            let ranges: Vec<_> = (0..count).map(|r| r * n / count..(r + 1) * n / count).collect();
            let size = ranges.iter().fold(high / (count.max(2) as f32 * lead), |s, r| s.min(wide / text(face, &words[r.clone()].join(" ")).width.max(0.3)));
            ranges.into_iter().enumerate().map(|(k, r)| (r, size, (k as f32 - (count - 1) as f32 / 2.0) * size * lead)).collect()
        }
    };
    for (range, size, dy) in rows {
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let own = text(face, words[i]);
            let x = (text(face, &words[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size;
            out.push(Laid { j: p.first + i, text: own, at: vec2(x, y + dy), size });
        }
    }
    out
}

/// A beat of the song (s): 107 to the minute.
const BEAT: f32 = 60.0 / 107.0;
/// How far below the middle of the inscription the great bell's lip hangs, and where its band's
/// middle stands on the screen (units).
const LIP: f32 = 290.0;
const MIDDLE: f32 = -20.0;

/// The blows that ring the bell in the last four seconds before `t`: when, how hard, to which side.
/// A sung word strikes it; the intro and the outro toll it alone, a long break beats it.
fn blows(score: &Score, t: f32) -> Vec<(f32, f32, f32)> {
    let mut out = Vec::new();
    let words = &score.words;
    let (a, b) = (words.partition_point(|w| w.from <= t - 4.0), words.partition_point(|w| w.from <= t));
    out.extend((a..b).map(|j| (words[j].from, if score.phrases[words[j].phrase].chorus { 1.0 } else { 0.7 }, if j % 2 == 0 { 1.0 } else { -1.0 })));
    let tolls = BEAT * 4.0;
    for k in ((t - 4.6) / tolls).ceil() as i32..=((t - 0.6) / tolls).floor() as i32 {
        let at = 0.6 + k as f32 * tolls;
        let strong = match score.part(at) {
            Part::Intro { left } if left > 0.8 => 1.0,
            Part::Outro { since } => (0.95 - since / 16.0).max(0.25),
            _ => continue,
        };
        out.push((at, strong, if k % 2 == 0 { 1.0 } else { -1.0 }));
    }
    for k in ((t - 4.0) / BEAT).ceil().max(0.0) as i32..=(t / BEAT).floor() as i32 {
        if matches!(score.part(k as f32 * BEAT), Part::Break { long, .. } if long > 6.0) {
            out.push((k as f32 * BEAT, 0.5, if k % 2 == 0 { 1.0 } else { -1.0 }));
        }
    }
    out
}

/// How far the bell is swung at `t` (radians): each blow sets it going, and a long break swings it
/// wide.
fn sway(score: &Score, t: f32) -> f32 {
    let hit: f32 = blows(score, t).iter().map(|&(at, strong, side)| { let a = t - at; if a < 0.0 { 0.0 } else { side * strong * 0.034 * (-a / 1.7).exp() * (a * 2.6).sin() } }).sum();
    let wide = match score.part(t) {
        Part::Break { long, into } if long > 6.0 => smooth(into / 1.5) * smooth((long - into) / 1.5),
        _ => 0.0,
    };
    (hit + 0.07 * wide * (t * TAU / (BEAT * 4.0)).sin()).clamp(-0.11, 0.11)
}

/// How strongly the bell is ringing at `t` (0-1): the last blow's glow dying away.
fn shine(score: &Score, t: f32) -> f32 {
    blows(score, t).iter().filter(|b| b.0 <= t).map(|&(at, strong, _)| strong * (-(t - at) / 0.9).exp() * smooth((t - at) / 0.1)).fold(0.0, f32::max)
}

/// `v` turned by `a` about `pivot`.
fn turned(v: Vec2, pivot: Vec2, a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    let d = v - pivot;
    pivot + vec2(d.x * c - d.y * s, d.x * s + d.y * c)
}

/// The great bell as it hangs now: how wide its lip is, how tall it is, the beam it swings
/// from and how far it is swung. Its own points are told from the middle of the inscription band
/// (x across, y down).
struct Hang {
    wide: f32,
    high: f32,
    pivot: Vec2,
    turn: f32,
}

impl Hang {
    fn new(cx: &Cx, t: f32) -> Hang {
        let wide = (cx.half.x * 1.8).min(1650.0);
        let high = wide * 1.05;
        Hang { wide, high, pivot: vec2(0.0, MIDDLE + LIP - high - 60.0), turn: sway(cx.score, t) }
    }

    /// Where a point of the bell stands on the screen (units).
    fn at(&self, local: Vec2) -> Vec2 {
        turned(vec2(local.x, MIDDLE + local.y), self.pivot, self.turn)
    }

    /// Half the bell's width at `y`: the lip flares, the shoulders round off to the crown.
    fn girth(&self, y: f32) -> f32 {
        let s = ((LIP - y) / self.high).clamp(0.0, 1.0);
        self.wide / 2.0 * (0.76 + 0.24 * (-s * 9.0).exp()) * (1.0 - 0.86 * smooth((s - 0.6) / 0.4))
    }

    /// A rule round the bell at `y`, bowed up in the middle as a ring seen from below.
    fn rule(&self, cx: &mut Cx, y: f32, width: f32, colour: Color32) {
        let g = self.girth(y) * 0.97;
        let line: Vec<Pos2> = (0..=36).map(|i| { let x = (i as f32 / 36.0 * 2.0 - 1.0) * g; cx.mid + self.at(vec2(x, y - 15.0 * (1.0 - (x / g).powi(2)))) * cx.u }).collect();
        cx.out.stroke(&line, false, width * cx.u, colour);
    }
}

/// Hells Bells's own: the line is cast in relief on the rim of the great bell, in dull bronze; the
/// bell swings with each sung word, the word glows hot and a ring of sound leaves it.
pub(super) fn toll(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade) = (cx.score, cx.t, cx.mid, cx.u, cx.fade);
    let bell = Hang::new(cx, t);
    let laid = lay(cx, phrase, [bell.wide * 0.68, 400.0, 1.04, 0.0], Some(if cx.score.phrases[phrase].n <= 3 { 2 } else { 3 }));
    let lift = if rgb(cx.look.ground).g() < 128 { Color32::WHITE } else { Color32::BLACK };
    let (sung, past, mark, depth, flare) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.mark), rgb(cx.look.depth), rgb(cx.look.glow[2]));
    // (The band the words stand in: a broad faint rule and a hairline above and below it.)
    for edge in [-1.0f32, 1.0] {
        let y = edge * 222.0;
        bell.rule(cx, y, 9.0, holo::a(depth, 0.5 * fade));
        bell.rule(cx, y + edge * 2.0, 1.6, holo::a(mark, 0.8 * fade));
        bell.rule(cx, y + edge * 14.0, 1.2, holo::a(mark, 0.4 * fade));
    }
    for l in &laid {
        let w = &score.words[l.j];
        let since = t - w.from;
        let heat = if since < 0.0 { 0.0 } else { (-since / 0.75).exp() };
        // (Struck, it lands larger and settles.)
        let size = l.size * (1.0 + if since < 0.0 { 0.0 } else { 0.07 * (1.0 - spring(since, 0.3, 0.55)) + 0.03 * cx.kick * heat });
        let [up, down] = l.text.reach();
        let c = if since < 0.0 { holo::mix(past, mark, 0.5) } else { holo::mix(holo::mix(past, mark, smooth(since / 0.3)), holo::mix(sung, lift, 0.55 * heat), heat) };
        let hung = &bell;
        let place = |off: Vec2| move |v: Vec2| Some(mid + hung.at(l.at + off + v * size) * u);
        let wide = l.text.width * size;
        if heat > 0.02 {
            cx.out.haze(holo::a(flare, 0.3 * heat * fade), &|x| ellipse(mid + bell.at(l.at) * u, vec2(wide / 2.0 + 0.5 * size, (up + down) * size / 2.0 + 0.3 * size) * (0.7 + 0.6 * x) * u, 24));
        }
        // (The ring of sound that leaves it.)
        if (0.0..0.8).contains(&since) {
            let s = since / 0.8;
            let ring = ellipse(mid + bell.at(l.at) * u, vec2(wide * 0.5 + 260.0 * smooth(s), (up + down) * size * 0.5 + 110.0 * smooth(s)) * u, 40);
            cx.out.stroke(&ring, true, 2.4 * u, holo::a(flare, 0.5 * (1.0 - s) * (1.0 - s) * fade));
        }
        // (Cast in relief: its shadow below, the metal, a lit edge above.)
        cx.out.word(&l.text, size * u, holo::a(Color32::BLACK, if lift == Color32::WHITE { 0.6 } else { 0.3 } * fade), Blur::None, &|_, _| Some(STILL), &place(vec2(2.6, 3.4)));
        let (top, low) = (holo::mix(c, lift, 0.25 + 0.3 * heat), holo::mix(c, depth, 0.45 - 0.3 * heat));
        cx.out.shade = Some(Box::new(move |v: Vec2| holo::mix(top, low, ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0))));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, fade), Blur::None, &|_, _| Some(STILL), &place(Vec2::ZERO));
        cx.out.shade = None;
        cx.out.outline(&l.text, size * u, holo::a(holo::mix(c, lift, 0.6), 0.55 * fade), 1.3 * u, 1.0, &place(vec2(-1.3, -1.7)));
    }
}

/// How lit the tower is: dark until the tolls of the intro have rung, dimmer as the song ends.
fn lit(score: &Score, t: f32) -> f32 {
    match score.part(t) {
        Part::Intro { .. } => { let first = score.phrases.first().map_or(8.0, |p| p.from); smooth((t - 2.5) / (first - 2.5).max(1.0)) }
        Part::Outro { since } => 1.0 - 0.6 * smooth(since / 10.0),
        _ => 1.0,
    }
}

/// A dark bell tower: its arch, the great bell hanging from its beam and swinging, rings of sound
/// leaving it with every blow, a red storm far off whose lightning lights the stone.
pub(super) fn belfry(cx: &mut Cx) {
    let (score, t, mid, u, half, kick) = (cx.score, cx.t, cx.mid, cx.u, cx.half, cx.kick);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let (sung, mark, depth, [warm, storm, flare]) = (rgb(cx.look.sung), rgb(cx.look.mark), rgb(cx.look.depth), cx.look.glow.map(rgb));
    let (lit, glow, bell) = (lit(score, t), shine(score, t), Hang::new(cx, t));
    let chorus = matches!(score.part(t), Part::Chorus | Part::Break { .. });
    // (Lightning: a flash every few seconds, more often when the song is loud.)
    let rate = if chorus { 0.7 } else { 0.33 };
    let flash: f32 = (-1..=0).map(|d| { let k = (t * rate).floor() as i32 + d; let a = t - (k as f32 + 0.15 + 0.6 * rnd(k.rem_euclid(9999) as usize, 9)) / rate; if a < 0.0 || rnd(k.rem_euclid(9999) as usize, 10) > 0.55 { 0.0 } else { (-a * 7.0).exp() * (0.7 + 0.3 * (a * 70.0).sin()) } }).sum::<f32>().min(1.0) * lit;
    // (The red storm far off, low behind the arch, at both sides.)
    for side in [-1.0f32, 1.0] {
        cx.out.haze(holo::a(storm, (0.30 + 0.5 * flash + 0.1 * kick) * lit), &|x| ellipse(on(side * half.x * 0.78, half.y * 0.82), vec2(half.x * 0.55, 330.0) * (0.45 + 0.9 * x) * u, 24));
    }
    // (The arch: piers of masonry at the edges, a pointed curve over them.)
    let a = half.x * 0.93;
    let stone = holo::a(holo::mix(depth, mark, 0.35), (0.28 + 0.4 * flash) * lit);
    for row in 0..=(2.0 * half.y / 96.0) as usize {
        let y = -half.y + row as f32 * 96.0;
        for side in [-1.0f32, 1.0] {
            cx.out.stroke(&[on(side * a, y), on(side * (half.x + 40.0), y)], false, 1.5 * u, holo::a(stone, 0.5));
            let jog = if row % 2 == 0 { 0.0 } else { 70.0 };
            cx.out.stroke(&[on(side * (a + 70.0 + jog), y), on(side * (a + 70.0 + jog), y + 96.0)], false, 1.5 * u, holo::a(stone, 0.5));
        }
    }
    let curve = |k: f32| -> Vec<Pos2> { (0..=40).map(|i| { let x = (i as f32 / 40.0 * 2.0 - 1.0) * (a + k); let y = -half.y * 0.97 - k + (half.y * 0.93) * (x.abs() / (a + k)).powf(1.7); on(x, y) }).collect() };
    for (k, w, al) in [(0.0, 4.0, 1.0), (26.0, 1.4, 0.6)] {
        cx.out.stroke(&curve(k), false, w * u, holo::a(stone, al));
    }
    for side in [-1.0f32, 1.0] {
        cx.out.stroke(&[on(side * a, -half.y * 0.04), on(side * a, half.y + 40.0)], false, 4.0 * u, stone);
    }
    // (The beam it hangs from, wherever the screen is tall enough to show it, and the rope.)
    let beam = bell.pivot.y - 12.0;
    if beam > -half.y {
        cx.out.stroke(&[on(-a, beam), on(a, beam)], false, 20.0 * u, holo::a(depth, 0.7 * lit));
        cx.out.stroke(&[on(-a, beam - 10.0), on(a, beam - 10.0)], false, 1.6 * u, holo::a(mark, 0.5 * lit));
    }
    // (The bell: faint in the middle where the words stand, bright along its edges.)
    let (rows, columns) = (20, 9);
    let body = 0.03 + 0.09 * lit;
    cx.out.net(columns, rows, &|x, y| {
        let side = x * 2.0 - 1.0;
        let s = y;
        let ly = LIP - s * bell.high;
        let g = bell.girth(ly);
        let rim = smooth((side.abs() - 0.7) / 0.3);
        let c = holo::mix(holo::mix(depth, warm, 0.3), mark, rim);
        (on(bell.at(vec2(side * g, ly)).x, bell.at(vec2(side * g, ly)).y), holo::a(c, (body + 0.3 * rim * lit + 0.14 * glow * (1.0 - 0.4 * s)) * (0.55 + 0.45 * (1.0 - s))))
    });
    let g = |s: f32| bell.girth(LIP - s * bell.high);
    for side in [-1.0f32, 1.0] {
        let edge: Vec<Pos2> = (0..=24).map(|i| { let s = i as f32 / 24.0; let ly = LIP - s * bell.high; let q = bell.at(vec2(side * g(s) * 0.97, ly)); on(q.x, q.y) }).collect();
        cx.out.stroke(&edge, false, 2.6 * u, holo::a(mark, (0.4 * lit + 0.5 * glow).min(0.95)));
        let sheen: Vec<Pos2> = (0..=24).map(|i| { let s = i as f32 * 0.7 / 24.0; let ly = LIP - s * bell.high; let q = bell.at(vec2(side * g(s) * 0.84, ly)); on(q.x, q.y) }).collect();
        cx.out.stroke(&sheen, false, 1.2 * u, holo::a(sung, (0.12 * lit + 0.4 * glow) * if side < 0.0 { 1.0 } else { 0.6 }));
    }
    // (The mouldings of the lip, and the clapper hanging just below it, swung the other way.)
    bell.rule(cx, LIP - 2.0, 3.0, holo::a(holo::mix(mark, sung, glow), (0.5 * lit + 0.45 * glow).min(1.0)));
    bell.rule(cx, LIP - 30.0, 1.2, holo::a(mark, 0.4 * lit));
    bell.rule(cx, LIP - bell.high * 0.45, 1.2, holo::a(mark, 0.25 * lit));
    let ball = turned(vec2(0.0, MIDDLE + LIP + 56.0), bell.pivot, -0.7 * sway(score, t - 0.3));
    cx.out.haze(holo::a(flare, 0.5 * glow), &|x| haze_ring(on(ball.x, ball.y), 70.0 * (0.4 + x) * u));
    cx.out.fill(&circle(on(ball.x, ball.y), 30.0 * u), holo::a(holo::mix(depth, mark, 0.5), (0.6 * lit).max(0.5 * glow)));
    cx.out.stroke(&circle(on(ball.x, ball.y), 30.0 * u), true, 1.6 * u, holo::a(mark, 0.8 * lit.max(glow)));
    // (Rings of sound: out from the bell at every blow, thin and bright with a broad faint one in step.)
    let c = bell.at(vec2(0.0, 40.0));
    for (at, strong, _) in blows(score, t) {
        for lag in [0.0, 0.2] {
            let age = t - at - lag;
            if !(0.0..2.4).contains(&age) || (lag > 0.0 && strong < 0.9) {
                continue;
            }
            let (e, alive) = (1.0 - (1.0 - age / 2.4).powi(2), (1.0 - age / 2.4).powf(1.5) * smooth(age / 0.06) * strong);
            let ring = ellipse(on(c.x, c.y), vec2(bell.girth(0.0) * 0.8 + 1150.0 * e, 330.0 + 760.0 * e) * u, 64);
            cx.out.stroke(&ring, true, 20.0 * u, holo::a(storm, 0.2 * alive));
            cx.out.stroke(&ring, true, 2.4 * u, holo::a(flare, 0.75 * alive));
        }
    }
    // (Embers blown up from the storm, more of them while the song is loud.)
    for k in 0..if chorus { 36 } else { 18 } {
        let life = (t * (0.05 + 0.04 * rnd(k, 3)) + rnd(k, 4)).fract();
        let at = on((rnd(k, 5) * 2.0 - 1.0) * half.x + 50.0 * (t * 0.7 + k as f32).sin(), half.y - life * 2.0 * half.y);
        let strong = (1.0 - life) * smooth(life * 8.0) * lit;
        cx.out.haze(holo::a(warm, 0.3 * strong), &|x| haze_ring(at, (2.0 + 2.5 * rnd(k, 6)) * u * (1.0 + 3.0 * x)));
        cx.out.fill(&haze_ring(at, (1.2 + 1.2 * rnd(k, 6)) * u), holo::a(flare, 0.7 * strong));
    }
}
