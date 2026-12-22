//! Hells Bells's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::haze_ring;
use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;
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
/// Damped motion of the bell, its lighter clapper and the light on the bronze. Sample from
/// song time so a seek needs no simulation. A blow starts at rest and dies away before expiry.
fn ringing(score: &Score, t: f32) -> [f32; 3] {
    let (mut shell, mut clapper, mut light) = (0.0, 0.0, 0.0f32);
    let mut strike = |at: f32, strong: f32, index: usize| {
        let age = t - at;
        let energy = strong * (-age / 1.5).exp() * smooth(4.0 - age);
        let impulse = if index % 2 == 0 { energy } else { -energy };
        shell += impulse * (age * 3.4).sin();
        clapper -= impulse * (age * 5.2).sin();
        light = light.max(energy * smooth(age / 0.14));
    };
    let words = &score.words;
    let (a, b) = (words.partition_point(|w| w.from <= t - 4.0), words.partition_point(|w| w.from <= t));
    for j in a..b {
        strike(words[j].from, if score.phrases[words[j].phrase].chorus { 1.0 } else { 0.7 }, j);
    }
    let tolls = BEAT * 4.0;
    for k in ((t - 4.6) / tolls).ceil().max(0.0) as i32..=((t - 0.6) / tolls).floor() as i32 {
        let at = 0.6 + k as f32 * tolls;
        let strong = match score.part(at) {
            Part::Intro { left } if left > 0.8 => 1.0,
            Part::Outro { since } => (0.95 - since / 16.0).max(0.25),
            _ => continue,
        };
        strike(at, strong, k as usize);
    }
    [0.062 * shell.tanh(), 0.24 * clapper.tanh(), light]
}

/// The great bell as it hangs now, on the whole screen (`half`): how tall it is (headstock to
/// lip), the point it swings from and how far it is swung. Its own points are told from that
/// point (x across, y down).
struct Hang {
    high: f32,
    pivot: Vec2,
    turn: Rot2,
}

impl Hang {
    /// On a wide screen the bell hangs on the right, beside the words; on a tall one, below them.
    fn new(half: Vec2, turn: f32) -> Hang {
        let (at, high) = if half.x < half.y {
            (vec2(0.0, 0.56 * half.y), (0.70 * half.y).min(1.6 * half.x))
        } else {
            (vec2(0.55 * half.x, 0.0), (1.42 * half.y).min(0.78 * half.x))
        };
        Hang { high, pivot: at - vec2(0.0, high / 2.0), turn: Rot2::from_angle(turn) }
    }

    /// Where a point of the bell stands on the screen (units).
    fn on(&self, local: Vec2) -> Vec2 {
        self.pivot + self.turn * local
    }

    /// Turn the rounded shoulder, waist and flared sound bow about the axis. Looking up
    /// slightly from below, the front edge of the mouth sits higher than the back edge.
    fn surface(&self, side: f32, y: f32) -> Vec2 {
        let shoulder = ((y - 0.1) / 0.12).clamp(0.0, 1.0);
        let waist = ((y - 0.22) / 0.74).max(0.0);
        let r = 0.095 + 0.135 * (shoulder * (2.0 - shoulder)).sqrt() + 0.05 * waist + 0.13 * waist.powi(4);
        self.on(vec2(side * r, y - 0.15 * r * (1.0 - side * side).max(0.0).sqrt()) * self.high)
    }

    /// Raised moulding follows the same surface as the bronze.
    fn rule(&self, cx: &mut Cx, y: f32, width: f32, colour: Color32) {
        let line = std::array::from_fn::<_, 49, _>(|i| cx.mid + self.surface(i as f32 / 24.0 - 1.0, y) * cx.u);
        cx.out.stroke(&line, false, width * self.high * cx.u, colour);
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
        let c = if since < 0.0 { holo::mix(rgb(cx.look.next), past, 0.45) } else { holo::mix(holo::mix(past, mark, smooth(since / 0.3)), holo::mix(sung, lift, 0.55 * heat), heat) };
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
        Part::Intro { .. } => smooth(t / score.phrases.first().map_or(8.0, |p| p.from.clamp(0.1, 8.0))),
        Part::Outro { since } => 1.0 - 0.6 * smooth(since / 10.0),
        _ => 1.0,
    }
}

/// A dark bell tower: its arch and the beam across it, the whole great bell hanging from its
/// headstock and swinging with the tolls, a red storm far off that glows and
/// ebbs slowly behind the stone, a few embers drifting up.
pub(super) fn belfry(cx: &mut Cx) {
    let (score, t, mid, u, half) = (cx.score, cx.t, cx.mid, cx.u, cx.half);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let (sung, mark, depth, [warm, storm, flare]) = (rgb(cx.look.sung), rgb(cx.look.mark), rgb(cx.look.depth), cx.look.glow.map(rgb));
    let [turn, clapper, glow] = ringing(score, t);
    let (lit, bell) = (lit(score, t), Hang::new(half, turn));
    let h = bell.high;
    let local = |x: f32, y: f32| mid + bell.on(vec2(x, y) * h) * u;
    let dark = holo::mix(rgb(cx.look.ground), depth, 0.12);
    let gold = holo::mix(mark, flare, 0.35 + 0.6 * glow);
    let chorus = matches!(score.part(t), Part::Chorus | Part::Break { .. });
    cx.ground(rgb(cx.look.ground));
    // (The far storm's glow ebbs and swells over many seconds.)
    let breath = 0.5 + 0.5 * (t * 0.3).sin();
    for side in [-1.0f32, 1.0] {
        cx.out.haze(holo::a(storm, (0.3 + 0.12 * breath) * lit), &|x| ellipse(on(side * half.x * 0.78, half.y * 0.82), vec2(half.x * 0.55, 330.0) * (0.45 + 0.9 * x) * u, 24));
    }
    scenery::paint(cx, crate::party_scenes::Scenery::Windows, [storm, warm], 0.82 * lit);
    cx.out.haze(holo::a(warm, (0.25 + 0.42 * glow) * lit), &|x| ellipse(local(0.0, 0.52), vec2(0.59, 0.77) * h * (0.26 + x) * u, 40));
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
    let beam = if half.x < half.y { 0.16 * half.y } else { -0.78 * half.y };
    for side in [-1.0, 1.0] {
        let curve = std::array::from_fn::<_, 33, _>(|j| {
            let f = j as f32 / 32.0;
            on(side * a * (1.0 - f * f), mix(beam, -half.y * 1.08, f))
        });
        cx.out.stroke(&curve, false, 12.0 * u, holo::a(stone, 0.6));
    }
    cx.out.fill(&[on(-a, beam - 14.0), on(a, beam - 14.0), on(a, beam + 14.0), on(-a, beam + 14.0)], holo::a(holo::mix(depth, Color32::BLACK, 0.3), 0.95 * lit));
    cx.out.stroke(&[on(-a, beam - 14.0), on(a, beam - 14.0)], false, 1.6 * u, holo::a(mark, 0.5 * lit));
    let light = lit.max(glow);
    for side in [-1.0, 1.0] {
        let pivot = local(side * 0.07, 0.0);
        cx.out.stroke(&[Pos2::new(pivot.x, mid.y + beam * u), pivot], false, 0.025 * h * u, holo::a(depth, light));
        let strap = std::array::from_fn::<_, 24, _>(|i| {
            let d = Vec2::angled(TAU * i as f32 / 24.0);
            local(side * 0.049 + d.x * 0.042, 0.077 + d.y * 0.06)
        });
        cx.out.stroke(&strap, true, 0.025 * h * u, holo::a(depth, light));
        cx.out.stroke(&strap, true, 0.005 * h * u, holo::a(gold, 0.7 * light));
    }
    let head = [local(-0.15, -0.012), local(0.15, -0.012), local(0.125, 0.04), local(-0.125, 0.04)];
    cx.out.fill(&head, holo::a(dark, light));
    cx.out.stroke(&head, true, 1.6 * u, holo::a(mark, 0.8 * light));
    // The light stays in the tower as the bronze turns. The shoulder catches a narrow
    // reflection, the waist a long one and the far edge the glow of the storm.
    let shine = holo::mix(flare, Color32::WHITE, 0.24 + 0.42 * glow);
    cx.out.net(53, 38, &|x, y| {
        let side = x * 2.0 - 1.0;
        let p = bell.surface(side, mix(0.1, 0.96, y));
        let shoulder = 1.0 - smooth(y / 0.16);
        let ray = side + 0.43 + 2.2 * turn + 0.25 * shoulder - 0.24 * y.powi(5);
        let band = |x: f32| 1.0 / (1.0 + x * x);
        let flame = band(ray * 3.2) + 0.42 * band((side - 0.73) * 5.0);
        let rim = side.powi(16);
        let c = holo::mix(dark, mark, (0.09 + 0.66 * flame + 0.21 * shoulder) * (1.0 - 0.68 * y.powi(3)));
        let c = holo::mix(c, gold, (0.52 * rim + 0.5 * band(ray * 8.0) + 0.28 * glow * y).min(1.0));
        let glint = band(ray * 24.0) * (0.4 + 0.55 * shoulder + 0.22 * glow);
        (on(p.x, p.y), holo::a(holo::mix(c, shine, glint + 0.42 * rim), light))
    });
    for side in [-1.0f32, 1.0] {
        let edge = std::array::from_fn::<_, 38, _>(|i| mid + bell.surface(side, mix(0.1, 0.96, i as f32 / 37.0)) * u);
        cx.out.stroke(&edge, false, 2.3 * u, holo::a(sung, 0.77 * light));
    }
    // (Its bands and the moulding of the lip; the clapper hanging just below, swung the other way.)
    for y in [0.19, 0.225, 0.30, 0.315, 0.755, 0.815, 0.835, 0.935] {
        bell.rule(cx, y, 0.012, holo::a(dark, 0.85 * light));
        bell.rule(cx, y - 0.005, 0.004, holo::a(gold, 0.92 * light));
    }
    // Cast ribs follow the curve of the sound bow. The face towards the
    // window catches the light as the bell swings through the vertical.
    for k in -7..=7 {
        let x = k as f32 * 0.138;
        let points = |offset: f32| std::array::from_fn::<_, 17, _>(|j| {
            let f = j as f32 / 16.0;
            mid + bell.surface(x + offset + 0.059 * (PI * f).sin(), 0.757 + 0.054 * f) * u
        });
        cx.out.stroke(&points(0.0), false, 0.009 * h * u, holo::a(dark, light));
        cx.out.stroke(&points(0.012), false, 0.004 * h * u, holo::a(shine, (0.42 + 0.48 * glow) * light));
    }
    let mouth = |r: f32| std::array::from_fn::<_, 72, _>(|i| {
        let d = Vec2::angled(TAU * i as f32 / 72.0);
        local(r * d.x, 0.96 + 0.15 * r * d.y)
    });
    cx.out.fill(&mouth(0.41), holo::a(dark, light));
    cx.out.stroke(&mouth(0.41), true, 0.012 * h * u, holo::a(gold, light));
    cx.out.stroke(&mouth(0.37), true, 0.006 * h * u, holo::a(depth, light));
    let dir = Vec2::angled(clapper + TAU / 4.0);
    let ball = local(0.84 * dir.x, 0.18 + 0.84 * dir.y);
    let radius = 0.052 * h * u;
    cx.out.haze(holo::a(flare, 0.5 * glow), &|x| haze_ring(ball, radius * (0.6 + 2.5 * x)));
    cx.out.stroke(&[local(0.72 * dir.x, 0.18 + 0.72 * dir.y), ball], false, 0.6 * radius, holo::a(mark, light));
    cx.out.fill(&circle(ball, radius), holo::a(depth, light));
    cx.out.stroke(&circle(ball, radius), true, 1.6 * u, holo::a(gold, light));
    cx.out.haze(holo::a(gold, 0.85 * light), &|x| haze_ring(ball - Vec2::splat(0.3 * radius), radius * (0.1 + 0.55 * x)));
    // (A few embers blown up from the storm, more of them in a chorus, slowly.)
    for k in 0..if chorus { 14 } else { 8 } {
        let life = (t * (0.03 + 0.02 * rnd(k, 3)) + rnd(k, 4)).fract();
        let at = on((rnd(k, 5) * 2.0 - 1.0) * half.x + 50.0 * (t * 0.2 + k as f32).sin(), half.y - life * 2.0 * half.y);
        let strong = (1.0 - life) * smooth(life * 8.0) * lit;
        cx.out.haze(holo::a(warm, 0.3 * strong), &|x| haze_ring(at, (2.0 + 2.5 * rnd(k, 6)) * u * (1.0 + 3.0 * x)));
        cx.out.fill(&haze_ring(at, (1.2 + 1.2 * rnd(k, 6)) * u), holo::a(flare, 0.7 * strong));
    }
}

#[test]
fn bell_clears_the_lyrics_and_the_frame_at_full_swing() {
    for half in [vec2(1280.0, 720.0), vec2(540.0, 960.0), vec2(500.0, 500.0), vec2(375.0, 1100.0)] {
        let screen = Rect::from_center_size(Pos2::ZERO, half * 2.0);
        let words = stage(screen, Stage::Belfry);
        for turn in [-0.062, 0.0, 0.062] {
            let bell = Hang::new(half, turn);
            for i in 0..=72 {
                let d = Vec2::angled(TAU * i as f32 / 72.0);
                let p = bell.on(vec2(0.41 * d.x, 0.96 + 0.0615 * d.y) * bell.high).to_pos2();
                assert!(screen.contains(p) && !words.contains(p), "{half:?} {p:?}");
            }
        }
    }
}

#[test]
fn bell_starts_at_rest_and_tolls_by_song_time() {
    let score = Score::default();
    assert_eq!(ringing(&score, 0.0), [0.0; 3]);
    let at = ringing(&score, 0.91);
    assert!(at[0] > 0.0 && at[1] < 0.0 && at[2] > 0.5);
    for frame in 0..1200 {
        let t = frame as f32 / 60.0;
        let [angle, clapper, light] = ringing(&score, t);
        assert!(angle.abs() <= 0.062 && clapper.abs() <= 0.24 && (0.0..=1.0).contains(&light));
        assert!((ringing(&score, t + 0.0001)[0] - angle).abs() < 0.0001);
    }
    assert_eq!(at, ringing(&score, 0.91));
}
