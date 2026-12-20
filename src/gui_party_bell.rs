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
/// The blows that ring the bell in the last four seconds before `t`: when, how hard, to which side.
/// A sung word strikes it; the intro and the outro toll it alone.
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
    out
}

/// How far the bell is swung at `t` (radians): a slow pendulum by the clock, under two degrees,
/// one swing in nine seconds.
fn sway(t: f32) -> f32 {
    0.03 * (t * TAU / 9.0).sin()
}

/// How strongly the bell is ringing at `t` (0-1): the last blow's glow dying away.
fn shine(score: &Score, t: f32) -> f32 {
    blows(score, t).iter().filter(|b| b.0 <= t).map(|&(at, strong, _)| strong * (-(t - at) / 1.6).exp() * smooth((t - at) / 0.3)).fold(0.0, f32::max)
}

/// `v` turned by `a` about `pivot`.
fn turned(v: Vec2, pivot: Vec2, a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    let d = v - pivot;
    pivot + vec2(d.x * c - d.y * s, d.x * s + d.y * c)
}

/// The great bell as it hangs now, on the whole screen (`half`): how tall it is (headstock to
/// lip), the point it swings from and how far it is swung. Its own points are told from that
/// point (x across, y down).
struct Hang {
    high: f32,
    pivot: Vec2,
    turn: f32,
}

impl Hang {
    /// On a wide screen the bell hangs on the right, beside the words; on a tall one, below them.
    fn new(cx: &Cx, t: f32) -> Hang {
        let half = cx.half;
        let (at, high) = if half.x < half.y { (vec2(0.0, 0.5 * half.y), 0.82 * half.y) } else { (vec2(0.55 * half.x, 0.0), 1.42 * half.y) };
        Hang { high, pivot: at - vec2(0.0, high / 2.0), turn: sway(t) }
    }

    /// Where a point of the bell stands on the screen (units).
    fn on(&self, local: Vec2) -> Vec2 {
        turned(self.pivot + local, self.pivot, self.turn)
    }

    /// The bell's lip, half across: the same on every screen.
    fn lip(&self) -> f32 {
        self.high * 0.36
    }

    /// Half the bell's width at `y` down from the pivot: crown and shoulders narrow, the waist
    /// slim, the lip flaring out. Zero above the crown.
    fn girth(&self, y: f32) -> f32 {
        let s = ((y / self.high - 0.1) / 0.86).clamp(0.0, 1.0);
        self.lip() * (0.2 + 0.8 * s.powf(1.5)) * (1.0 + 0.14 * smooth((s - 0.85) / 0.15)) * smooth(s * 40.0).max(0.001)
    }

    /// A rule round the bell at `y`, bowed down in the middle as a ring seen from above.
    fn rule(&self, cx: &mut Cx, y: f32, width: f32, colour: Color32) {
        let g = self.girth(y) * 0.98;
        let line: Vec<Pos2> = (0..=36).map(|i| { let x = (i as f32 / 36.0 * 2.0 - 1.0) * g; cx.mid + self.on(vec2(x, y + 12.0 * (1.0 - (x / g).powi(2)))) * cx.u }).collect();
        cx.out.stroke(&line, false, width * cx.u, colour);
    }
}

/// Hells Bells's own: the line stands beside the great bell in bronze, as large as the stage
/// allows and still (the bell alone swings); the word being sung glows hot, then settles.
pub(super) fn toll(cx: &mut Cx, phrase: usize) {
    super::rock::carry(cx, phrase, toll_line);
}

fn toll_line(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let laid = lay(cx, phrase, [(half.x * 1.75).min(1300.0), (half.y * 1.5).min(900.0), 1.04, 0.0], None);
    let lift = if rgb(cx.look.ground).g() < 128 { Color32::WHITE } else { Color32::BLACK };
    let (sung, past, mark, depth) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.mark), rgb(cx.look.depth));
    for l in &laid {
        let w = &score.words[l.j];
        let since = t - w.from;
        let heat = if since < 0.0 { 0.0 } else { (-since / 0.75).exp() };
        let size = l.size;
        let [up, down] = l.text.reach();
        let c = if since < 0.0 { holo::mix(past, mark, 0.5) } else { holo::mix(holo::mix(past, mark, smooth(since / 0.3)), holo::mix(sung, lift, 0.55 * heat), heat) };
        let place = |off: Vec2| move |v: Vec2| Some(mid + (l.at + off + v * size) * u);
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

/// A dark bell tower: its arch and the beam across it, the whole great bell hanging from its
/// headstock and swinging a degree or two in nine seconds, a red storm far off that glows and
/// ebbs slowly behind the stone, a few embers drifting up.
pub(super) fn belfry(cx: &mut Cx) {
    let (score, t, mid, u, half) = (cx.score, cx.t, cx.mid, cx.u, cx.half);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let (sung, mark, depth, [warm, storm, flare]) = (rgb(cx.look.sung), rgb(cx.look.mark), rgb(cx.look.depth), cx.look.glow.map(rgb));
    let (lit, glow, bell) = (lit(score, t), shine(score, t), Hang::new(cx, t));
    let chorus = matches!(score.part(t), Part::Chorus | Part::Break { .. });
    cx.ground(rgb(cx.look.ground));
    // (The far storm's glow ebbs and swells over many seconds.)
    let breath = 0.5 + 0.5 * (t * 0.3).sin();
    for side in [-1.0f32, 1.0] {
        cx.out.haze(holo::a(storm, (0.3 + 0.12 * breath) * lit), &|x| ellipse(on(side * half.x * 0.78, half.y * 0.82), vec2(half.x * 0.55, 330.0) * (0.45 + 0.9 * x) * u, 24));
    }
    // (The arch: piers of masonry at the edges, a pointed curve over them.)
    let a = half.x * 0.93;
    let stone = holo::a(holo::mix(depth, mark, 0.35), (0.28 + 0.1 * breath) * lit);
    for row in 0..=(2.0 * half.y / 96.0) as usize {
        let y = -half.y + row as f32 * 96.0;
        for side in [-1.0f32, 1.0] {
            cx.out.stroke(&[on(side * a, y), on(side * (half.x + 40.0), y)], false, 1.5 * u, holo::a(stone, 0.5));
            let jog = if row % 2 == 0 { 0.0 } else { 70.0 };
            cx.out.stroke(&[on(side * (a + 70.0 + jog), y), on(side * (a + 70.0 + jog), y + 96.0)], false, 1.5 * u, holo::a(stone, 0.5));
        }
    }
    for side in [-1.0f32, 1.0] {
        cx.out.stroke(&[on(side * a, -half.y), on(side * a, half.y + 40.0)], false, 4.0 * u, stone);
    }
    // (The belfry's beam across the arch, and the headstock the bell hangs from.)
    let beam = bell.pivot.y - 18.0;
    cx.out.fill(&[on(-a, beam - 14.0), on(a, beam - 14.0), on(a, beam + 14.0), on(-a, beam + 14.0)], holo::a(holo::mix(depth, Color32::BLACK, 0.3), 0.95 * lit));
    cx.out.stroke(&[on(-a, beam - 14.0), on(a, beam - 14.0)], false, 1.6 * u, holo::a(mark, 0.5 * lit));
    let hs = bell.lip() * 0.34;
    let head: Vec<Pos2> = [vec2(-hs, -8.0), vec2(hs, -8.0), vec2(hs, bell.high * 0.075), vec2(-hs, bell.high * 0.075)].map(|v| mid + bell.on(v) * u).to_vec();
    cx.out.fill(&head, holo::a(holo::mix(depth, Color32::BLACK, 0.2), 0.97 * lit));
    cx.out.stroke(&head, true, 1.6 * u, holo::a(mark, 0.6 * lit));
    // (The bell, whole: dark bronze in the shade at the right, lit along the left and its rim.)
    let (rows, columns) = (24, 11);
    let (top, low) = (bell.high * 0.075, bell.high * 0.96);
    cx.out.net(columns, rows, &|x, y| {
        let side = x * 2.0 - 1.0;
        let ly = mix(top, low, y);
        let p = bell.on(vec2(side * bell.girth(ly), ly));
        let sheen = smooth((0.55 - (side + 0.45).abs()) / 0.55);
        let c = holo::mix(holo::mix(depth, mark, 0.25 + 0.45 * sheen), sung, 0.2 * glow);
        (on(p.x, p.y), holo::a(c, (0.78 + 0.2 * glow) * (0.4 + 0.6 * lit)))
    });
    for side in [-1.0f32, 1.0] {
        let edge: Vec<Pos2> = (0..=24).map(|i| { let ly = mix(top, low, i as f32 / 24.0); let q = bell.on(vec2(side * bell.girth(ly), ly)); on(q.x, q.y) }).collect();
        cx.out.stroke(&edge, false, 2.6 * u, holo::a(holo::mix(mark, sung, glow), (0.55 * lit + 0.4 * glow).min(0.95)));
    }
    // (Its bands and the moulding of the lip; the clapper hanging just below, swung the other way.)
    for (y, w, al) in [(0.3, 1.4, 0.45), (0.55, 1.4, 0.4), (0.62, 1.4, 0.3), (0.92, 3.4, 0.7)] {
        bell.rule(cx, bell.high * y, w, holo::a(holo::mix(mark, sung, glow), (al * lit + 0.4 * glow).min(1.0)));
    }
    let ball = turned(bell.pivot + vec2(0.0, bell.high * 1.03), bell.pivot, bell.turn - 0.7 * sway(t - 0.3));
    cx.out.haze(holo::a(flare, 0.4 * glow), &|x| haze_ring(on(ball.x, ball.y), 50.0 * (0.4 + x) * u));
    cx.out.fill(&circle(on(ball.x, ball.y), 24.0 * u), holo::a(holo::mix(depth, mark, 0.5), 0.9));
    cx.out.stroke(&circle(on(ball.x, ball.y), 24.0 * u), true, 1.6 * u, holo::a(mark, 0.8 * lit.max(glow)));
    // (A few embers blown up from the storm, more of them in a chorus, slowly.)
    for k in 0..if chorus { 14 } else { 8 } {
        let life = (t * (0.03 + 0.02 * rnd(k, 3)) + rnd(k, 4)).fract();
        let at = on((rnd(k, 5) * 2.0 - 1.0) * half.x + 50.0 * (t * 0.2 + k as f32).sin(), half.y - life * 2.0 * half.y);
        let strong = (1.0 - life) * smooth(life * 8.0) * lit;
        cx.out.haze(holo::a(warm, 0.3 * strong), &|x| haze_ring(at, (2.0 + 2.5 * rnd(k, 6)) * u * (1.0 + 3.0 * x)));
        cx.out.fill(&haze_ring(at, (1.2 + 1.2 * rnd(k, 6)) * u), holo::a(flare, 0.7 * strong));
    }
}
