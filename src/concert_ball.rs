//! "Big Balls": one evening in high society, told along the song. The drive up to the palace, the
//! hall and its host, the papers, the balls themselves, the guest list, the fancy dress, the buffet
//! and the last bow. The story runs by single words the song says, as the chess one does.
use super::guests::{self, Ball};
use super::*;

/// The words its story goes by, and when they come by the usual timing (s).
pub(super) const NAMED: [(&str, f32); 14] = [
    ("society", 22.7), ("pages", 33.8), ("biggest", 52.8), ("bouncing", 57.3), ("guest", 66.4), ("higher", 69.), ("fire", 73.6),
    ("charity", 93.6), ("dress", 96.1), ("pleasure", 98.4), ("left", 103.7), ("right", 104.9), ("night", 109.4), ("cocktail", 138.2),
];

/// The hall (metres): from the middle to a wall, up to the ceiling, and how far off the great stairs end.
const WIDE: f32 = 9.;
const HIGH: f32 = 8.4;
const DEEP: f32 = 15.;

pub(super) const GOLD: u32 = 0xE9B95A;
pub(super) const SHINE: u32 = 0xFFE9B0;
const MARBLE: u32 = 0xF1E4D0;
const WINE: u32 = 0x6A1E36;
const VELVET: u32 = 0xB01B34;
const NIGHT: u32 = 0x0B1030;

/// Where the eye is during the evening: to the side, up, into the hall, how near it draws things, and
/// how high its own height lies in the picture.
const VIEWS: [(f32, [f32; 5]); 18] = [
    (0., [0., 7.2, -3.6, 1., -0.4]), (17.6, [0., 3.9, -3.2, 1., -0.24]), (23.8, [0., 3.5, -2.6, 1., 0.02]), (27.4, [0.5, 3.9, -3.4, 1., -0.24]),
    (33., [-0.5, 4.2, -3.6, 0.96, -0.28]), (37., [0.9, 3.4, -2.2, 1.04, -0.2]), (46., [-0.9, 3.5, -2.4, 1.04, -0.2]), (54.6, [0., 2.6, -3., 1., -0.12]),
    (63.6, [0.4, 3.9, -3.2, 1., -0.24]), (67., [0., 5.9, -3.4, 1., -0.12]), (72.4, [-1.1, 3.6, -2.6, 1.05, -0.22]), (82.4, [1.2, 3.3, -2.3, 1.06, -0.2]),
    (91., [0., 3.9, -3.2, 1., -0.24]), (100.4, [0., 2.8, -3.2, 1., -0.14]), (105.2, [0., 3.8, -1.7, 1.12, -0.2]), (109.6, [0., 4.9, -3.6, 1., -0.3]),
    (131.2, [0.3, 3.7, -3., 1., -0.24]), (144.4, [0., 2.2, -3.4, 1.04, -0.18]),
];

/// Who stands on the butler's list.
pub(super) const LIST: [&str; 8] = ["Lady Marble", "Baron von Bounce", "Count Rollo", "Dame Dribble", "Lord Globe", "Miss Pearl", "Duke of Orb", "Sir Round"];

/// The eye in the hall: where it stands (metres to the right, up, into the hall), how near it draws
/// what it sees, and at which height of the picture its own height lies.
#[derive(Clone, Copy)]
pub(super) struct Eye {
    pub at: [f32; 3],
    pub near: f32,
    pub level: f32,
}

impl Eye {
    /// Where a point of the hall is seen, and how large a metre is there.
    pub(super) fn on(&self, [x, y, z]: [f32; 3]) -> (Vec2, f32) {
        let s = self.near / (z - self.at[2]).max(0.4);
        (v((x - self.at[0]) * s, self.level - (y - self.at[1]) * s), s)
    }
}

/// How much of something shows that comes at `from` and goes at `to`, each in `soft` seconds.
pub(super) fn during(t: f32, from: f32, to: f32, soft: f32) -> f32 {
    smooth((t - from) / soft) * smooth((to - t) / soft)
}

/// Where the ball that hops along lands: when, on which spot, how large the words there are.
#[derive(Clone, Copy)]
pub(super) struct Stand {
    pub from: f32,
    pub at: Vec2,
    pub size: f32,
}

/// Which ball hops along, by the time of the story.
fn leader(t: f32) -> Ball {
    use guests::Ball::*;
    match t {
        ..19. => Gold,
        ..30.6 => Pearl,
        ..55.2 => Gold,
        ..64.6 => Beach,
        ..69.6 => Pool(8),
        ..74.2 => Fire,
        ..93.4 => Basket,
        ..98.2 => Bauble,
        ..101.2 => Glass,
        ..105.2 => Beach,
        ..110. => Bauble,
        ..131.4 => Gold,
        ..145.6 => Pearl,
        _ => Bowling,
    }
}

/// The ball that hops from word to word as they are sung.
pub(super) fn hop(cx: &mut Cx, stands: &[Stand]) {
    let Some(first) = stands.first().copied() else { return };
    let (t, story) = (cx.t, chess::clock(cx.score, cx.t, &NAMED) - cx.t);
    let large = |s: &Stand| 9. + 0.21 * s.size;
    // Its middle, how large it is, how far it is pressed flat, since when it is up, and where it was.
    let go = |t: f32| -> (Vec2, f32, f32, f32, Stand) {
        let k = stands.partition_point(|s| s.from <= t);
        if k == 0 {
            let (r, left) = (large(&first), first.from - t);
            return (first.at - v(0., r + 2400. * left * left), r, -0.1, 9., first);
        }
        // (On a word that is held it goes on hopping, and leaves in time for the next.)
        let (last, next) = (stands[k - 1], stands.get(k));
        let (long, since) = (next.map_or(f32::MAX, |n| n.from - last.from), t - last.from);
        let leap = if long < 0.85 { long } else { 0.55 };
        let stay = long - leap;
        let (hop, f, goal, rise) = if since < stay {
            let hop = if next.is_some() { stay / (stay / 0.46).round().max(1.) } else { 0.5 };
            (hop, (since / hop).fract(), last, 0.38 * last.size)
        } else {
            (leap, ((since - stay) / leap.max(0.01)).min(1.), *next.unwrap_or(&last), (0.22 + 1.25 * leap) * last.size)
        };
        let (r, up) = (mix(large(&last), large(&goal), f), f * hop);
        let press = 0.34 * (1. - up / 0.09).max(0.) - 0.09 * (1. - 2. * f).abs();
        (last.at + (goal.at - last.at) * f - v(0., r * (1. - press.max(0.)) + rise * 4. * f * (1. - f)), r, press, up, last)
    };
    let (at, r, press, up, last) = go(t);
    let what = leader(last.from + story);
    let light = ink(if what == Ball::Fire { 0xFF7A1C } else { SHINE });
    let mut art = Art { out: &mut cx.out, mid: cx.mid, u: cx.u, t, cues: Cues::default() };
    if up < 0.32 {
        let q = up / 0.32;
        art.rim(last.at, v(1. + 2.6 * q, 0.3 + 0.7 * q) * r, 5. * (1. - q), a(light, 0.8 * (1. - q)));
    }
    for i in (1..11).rev() {
        let (p, r, ..) = go(t - 0.014 * i as f32);
        art.dot(p, r * (0.8 - 0.06 * i as f32), a(light, 0.15 - 0.012 * i as f32));
    }
    art.halo(at, Vec2::splat(2. * r), a(light, 0.42));
    let mark = art.out.mark();
    art.dot(at + v(0.08, 0.14) * r, 1.06 * r, a(ink(0x1E0710), 0.55));
    art.ball(at, r, what, [2.6 * t, 0.8 * t], press, 1.);
    let way: Vec<_> = (0..7).rev().map(|i| (go(t - i as f32 / 560.).0 - at) * art.u).collect();
    if way[0].length() > 2. {
        art.out.smear(mark, &way);
    }
}

/// The outline of an arch (metres): its foot, half its width, and where its bow begins and how high that rises.
pub(super) fn arch(x: f32, foot: f32, half: f32, spring: f32, rise: f32) -> Vec<Vec2> {
    let bow = (0..=14).map(|i| { let d = Vec2::angled(PI * i as f32 / 14.); v(x + half * d.x, spring + rise * d.y) });
    [v(x + half, foot)].into_iter().chain(bow).chain([v(x - half, foot)]).collect()
}

/// How many pins stand before the `row`th row.
fn pins_of(row: usize) -> usize {
    row * (row + 1) / 2
}

impl Art<'_> {
    pub(super) fn ballroom(&mut self, h: Vec2) {
        let t = self.t;
        let wide = h.y < 0.8 * h.x;
        if t < 17. {
            self.drive(h);
        } else {
            self.evening(h);
            // The hall leans with the step to the left and the one to the right.
            let tilt = 0.055 * (during(t, 104.5, 105.7, 0.6) - during(t, 103.3, 104.7, 0.6));
            if tilt != 0. {
                let (mid, turn) = (self.mid, Rot2::from_angle(tilt));
                self.out.sway(&|p| mid + turn * (p - mid) * (1. + 1.6 * tilt.abs()));
            }
            self.globe(h);
            self.guests_of_honour(h, wide);
        }
        // Gold floods out of the doors as they open.
        let flood = smooth((t - 15.7) / 1.2) * smooth((18.5 - t) / 1.4);
        if flood > 0. {
            self.wash(Vec2::ZERO, 2.2 * h, a(ink(0xFFF0C4), flood), a(ink(0xF2B04A), flood));
        }
        self.last_curtain(h);
    }

    /// The hall and all who are in it.
    fn evening(&mut self, h: Vec2) {
        let t = self.t;
        let [x, y, z, near, level] = chess::turned(&VIEWS, t, 4.);
        let eye = Eye { at: [x + 0.25 * (0.13 * t).sin(), y, z], near: 1.35 * near * h.y.min(1.3 * h.x), level: level * h.y };
        self.hall(&eye, h);
        // Night and day race past the windows until the next ball.
        let race = during(t, 107.8, 110.2, 0.5);
        let dusk = (during(t, 51.2, 55.6, 0.8) + during(t, 86.9, 92., 0.8) + 0.8 * during(t, 109.8, 131.4, 1.2)).min(1.);
        let shade = [(ink(0x140A38), 0.5 * dusk), (blend(ink(0x1A2A78), ink(0xFFB050), 0.5 + 0.5 * (9. * t).sin()), 0.36 * race), (ink(0x8A2A08), 0.3 * during(t, 69.4, 75., 1.))];
        for (c, strong) in shade {
            if strong > 0. {
                self.wash(Vec2::ZERO, 2.2 * h, a(c, strong), a(c, 0.7 * strong));
            }
        }
        if dusk > 0. {
            self.whirl(h, dusk);
        }
        // Everybody and everything on the floor, the farthest first.
        let mut there: Vec<(f32, usize, [f32; 3])> = (0..10).map(|k| { let p = self.stands(k); (p[2], k, p) }).collect();
        there.extend((0..30).filter_map(|k| self.bounces(k).map(|p| (p[2], 100 + k, p))));
        if t < 28. {
            // The host comes down his stairs, and bows at the last one.
            let down = smooth((t - 17.4) / 4.6);
            there.push((mix(13.6, 9.4, down), 200, [0., 2.5 * (1. - down) + 0.05 * (9. * t).sin().abs() * (1. - down), mix(13.6, 9.4, down)]));
        }
        if (100.6..105.8).contains(&t) {
            there.push((3.9, 300, [4.4 * (smooth((t - 104.3) / 0.8) * 2. - 1.) * smooth((t - 102.9) / 0.9), 0., 3.9]));
        }
        there.sort_by(|p, q| q.0.total_cmp(&p.0));
        let lane = smooth((t - 144.8) / 0.8);
        if lane > 0. {
            self.bowling(&eye, lane);
        }
        self.musicians(&eye);
        for (_, k, p) in there {
            self.guest(&eye, k, p);
        }
        for side in [-1., 1.] {
            self.chandelier(&eye, [side * 5.4, 7.1, 10.4], 1., 0.5);
        }
        self.chandelier(&eye, [0., 7.3, 6.4], 1.55, 1.);
        self.pit(h);
        self.fires(h);
        // It is darker where the words stand, and towards the corners.
        self.halo(v(0., 0.02 * h.y), v(0.86 * h.x, 0.62 * h.y), a(ink(0x12040C), 0.62 - 0.3 * self.cues.free));
        let (mid, u) = (self.mid, self.u);
        self.out.net(13, 9, &|x, y| {
            let p = v(2. * x - 1., 2. * y - 1.);
            (mid + p * h * 1.02 * u, a(ink(0x0A0208), 0.7 * smooth((p.length() - 0.72) / 0.8)))
        });
    }

    /// Where the `k`th couple is (metres): in two rows while the host comes down, then round the star.
    fn stands(&self, k: usize) -> [f32; 3] {
        let t = self.t;
        let side = if k % 2 == 0 { -1. } else { 1. };
        let way = TAU * k as f32 / 10. + 0.13 * (t - 28.);
        let far = 1. + 0.16 * (0.4 * t + 2. * k as f32).sin();
        let ring = [4.9 * far * way.cos(), 0., 5.7 + 3.5 * far * way.sin()];
        let row = [side * (3.3 + 0.5 * (k / 2 % 2) as f32), 0., 1.7 + 2. * (k / 2) as f32];
        // (In rows again along the bowling lane.)
        let (go, back) = (smooth((t - 28.3 - 0.14 * k as f32) / 2.4), smooth((t - 143.6 - 0.06 * k as f32) / 1.8));
        let mut p: [f32; 3] = std::array::from_fn(|i| mix(row[i], ring[i], go * (1. - back)));
        let hop = 0.4 * (PI * (1.15 * t + 0.13 * k as f32)).sin().abs() * (during(t, 57., 64.8, 0.6) + during(t, 101.2, 105.4, 0.6));
        let float = 3.9 * smooth((t - 67.2 - 0.13 * k as f32) / 3.) * smooth((74.4 - 0.1 * k as f32 - t) / 2.4) * (1. + 0.12 * (1.3 * t + k as f32).sin());
        p[1] = hop + float;
        p
    }

    /// Where the `k`th of the balls that bounce through the hall is, if it is there.
    fn bounces(&self, k: usize) -> Option<[f32; 3]> {
        let t = self.t;
        let (from, to) = (55.5 + 0.13 * k as f32, 64.2 + 0.09 * k as f32);
        if t < from || t > to + 1.4 {
            return None;
        }
        // (Let go under the ceiling; then each hops at its own pace.)
        let (pace, fall) = (1.05 + 0.6 * rnd(k, 62), 0.85);
        let since = t - from - fall;
        let f = (since / pace).rem_euclid(1.);
        let y = if since < 0. { 8. * (1. - (1. + since / fall).powi(2)) } else { (1.2 + 3. * rnd(k, 63)) * 4. * f * (1. - f) };
        let side = 2. * rnd(k, 61) - 1.;
        Some([7. * side + 0.5 * (0.7 * t + k as f32).sin() + 9. * side.signum() * smooth((t - to) / 1.4), y, 0.6 + 11.4 * rnd(k, 64)])
    }

    /// One of those on the floor: a couple, a ball, the host, the giant ball.
    fn guest(&mut self, eye: &Eye, k: usize, p: [f32; 3]) {
        let t = self.t;
        let ((at, s), (floor, _)) = (eye.on(p), eye.on([p[0], 0., p[2]]));
        match k {
            0..100 => {
                let raise = during(t, 109.9 + 0.1 * k as f32, 130.8, 0.8).max(smooth((t - 145.4) / 0.6));
                let fancy = smooth((t - 94.5 - 0.15 * (p[0] + 6.)) / 0.5);
                let dance = smooth((t - 28.3 - 0.14 * k as f32) / 1.6) * (1. - smooth((t - 143.6) / 1.));
                let way = 0.7 * k as f32 + 1.25 * (t - 28.) * dance + (1. - dance) * 0.2 * (0.8 * t + k as f32).sin();
                if p[1] > 0.6 {
                    self.balloons(at - v(0., 1.4 * s), s, k);
                }
                self.local(at, 0.01 * s).couple(k, way, 3.2 * t + 1.7 * k as f32, fancy, raise);
                let sparkle = during(t, 94.4 + 0.15 * (p[0] + 6.), 95.5 + 0.15 * (p[0] + 6.), 0.3);
                for i in 0..if sparkle > 0. { 9 } else { 0 } {
                    let q = v(2. * rnd(i, 71) - 1., -2. * rnd(i, 72)) * s;
                    self.gleam(at + q, 0.24 * s * sparkle * (0.5 + 0.5 * (12. * t + 5. * i as f32).sin()), ink(SHINE));
                }
            }
            200 => {
                let bow = during(t, 22.2, 24.2, 0.6);
                let mark = self.out.mark();
                self.local(at, 0.0112 * s).gentleman(Vec2::ZERO, [0x4A3AA8, GOLD, 0x241612, 0xF6C8A0], 0., 9. * t * smooth((22. - t) / 0.6), true, 0.);
                self.bow(mark, at - v(0., 1.05 * s), bow, 1.);
            }
            300 => {
                let (pace, r) = (1.18, 1.35);
                let f = ((t - 100.6) / pace).rem_euclid(1.);
                let (up, press) = (3.6 * 4. * f * (1. - f), 0.34 * (-(f.min(1. - f) / 0.07).powi(2)).exp());
                self.halo(floor, v(1.9, 0.55) * r * s * (1. - 0.12 * up), a(BLACK, 0.6 - 0.1 * up));
                self.ball(at - v(0., (up + r * (1. - press)) * s), r * s, Ball::Beach, [1.6 * t, 0.5], press - 0.16 * (1. - 2. * f).abs() * (1. - press / 0.34), 1.);
            }
            _ => {
                let (what, r) = (guests::ALL[k % 12], 0.26 + 0.2 * rnd(k, 65));
                let low = (p[1] / 0.35).min(1.);
                self.halo(floor, v(1.7, 0.5) * r * s, a(BLACK, 0.55 / (1. + 0.5 * p[1])));
                self.ball(at - v(0., r * s * (0.8 + 0.2 * low)), r * s, what, [2. * t + k as f32, 1.3 * t], 0.3 * (1. - low) - 0.12 * low, 1.);
            }
        }
    }

    /// Five balloons that carry a couple, their strings in one hand.
    fn balloons(&mut self, hand: Vec2, s: f32, k: usize) {
        for i in 0..5 {
            let f = i as f32 - 2.;
            let at = hand + v(0.34 * f + 0.08 * (1.4 * self.t + f + k as f32).sin(), -1.75 - 0.5 * ((i % 2) as f32) + 0.09 * f * f) * s;
            let c = ink([0xF0405A, 0xFFC62E, 0x3A9AF0, 0x5ACB6A, 0xF08AC8][(i + k) % 5]);
            self.line([at, hand + v(0.12 * f, -0.7) * s, hand], 0.012 * s, a(ink(0xFFF6E0), 0.7));
            self.oval(at, v(0.27, 0.34) * s, blend(c, ink(0x2A0614), 0.4));
            self.halo(at - v(0.05, 0.07) * s, v(0.27, 0.32) * s, c);
            self.shape([at + v(0., 0.32) * s, at + v(0.05, 0.4) * s, at + v(-0.05, 0.4) * s], c);
            self.oval(at + v(-0.1, -0.15) * s, v(0.045, 0.075) * s, a(WHITE, 0.8));
        }
    }

    /// Spots of light that wander over the walls and the floor from the ball of mirrors, and its beams.
    fn whirl(&mut self, h: Vec2, strong: f32) {
        let t = self.t;
        let colours = [0xFFE6A0, 0xFF8AC0, 0x8AC8FF, 0xC8A0FF, 0xA0FFD0].map(ink);
        for i in 0..9 {
            let way = Vec2::angled(TAU * i as f32 / 9. + 0.35 * t);
            self.ray(v(0., -0.8 * h.y), v(way.x * 1.3 * h.x, (0.75 + 0.5 * way.y) * 1.6 * h.y), 0.1, a(colours[i % 5], 0.42 * strong));
        }
        for i in 0..90 {
            let (up, way) = (1.25 * rnd(i, 81) - 0.25, TAU * rnd(i, 82) + 0.42 * t);
            let p = v(1.15 * h.x * way.sin() * (1. - 0.2 * up * up), h.y * (1.7 * up - 0.75 + 0.1 * way.cos()));
            let r = (6. + 9. * rnd(i, 83)) * v(1. + 0.8 * way.sin().abs(), 0.8);
            self.oval(p, r, a(colours[i % 5], (0.2 + 0.3 * way.cos().max(-0.5)) * strong));
        }
    }

    /// Balls of every kind rise like water from below until the hall is full.
    fn pit(&mut self, h: Vec2) {
        let t = self.t;
        let full = smooth((t - 58.4) / 3.4) * smooth((66.6 - t) / 2.4);
        if full <= 0. {
            return;
        }
        let r = 0.1 * h.y.min(1.2 * h.x);
        let n = (2.3 * h.x / (1.62 * r)) as usize;
        for row in 0..3 {
            if row == 1 {
                self.cat(h, r);
            }
            for i in 0..n {
                let k = 31 * row + i;
                let x = (i as f32 + if row % 2 == 0 { 0.5 } else { 0. }) / n as f32 * 2.3 - 1.15;
                let y = h.y + 1.3 * r + (row as f32 * 1.05 - 3.5 * full) * r + 0.3 * r * (1.6 * t + 1.9 * i as f32 + row as f32).sin();
                self.ball(v(x * h.x + 0.2 * r * rnd(k, 5), y), r * (0.86 + 0.3 * rnd(k, 6)), guests::ALL[(5 * k + row) % 12], [0.5 * t * (rnd(k, 7) - 0.5) + k as f32, 1.7 * k as f32], 0., 0.62 + 0.19 * row as f32);
            }
        }
    }

    /// Balls of fire circle the words, and flames leap up along the edge.
    fn fires(&mut self, h: Vec2) {
        let t = self.t;
        let burn = during(t, 69.2, 74.8, 0.9);
        if burn <= 0. {
            return;
        }
        let way = v(0.8 * h.x, if h.y < 0.8 * h.x { 0.7 } else { 0.52 } * h.y);
        for i in 0..6 {
            let on = |back: f32| { let q = Vec2::angled(TAU * i as f32 / 6. + 1.5 * t - back) * way * (1.5 - 0.5 * burn); q + v(0., 0.03 * h.y * (3. * t + i as f32).sin()) };
            let r = (0.075 + 0.02 * (i % 2) as f32) * h.y.min(1.5 * h.x) * burn;
            let (mid, u) = (self.mid, self.u);
            self.out.net(13, 5, &|x, y| {
                let (p, side) = (on(0.72 * x), (on(0.72 * x) - on(0.72 * x + 0.02)).normalized().rot90());
                let q = 2. * y - 1.;
                let lick = 1. + 0.3 * (11. * x - 13. * t + 5. * i as f32).sin() * x;
                (mid + (p + side * q * r * (1. - x).powf(0.7) * lick) * u, a(blend(blend(ink(0xFFF2A0), ink(0xFF8A14), (2.2 * x).min(1.)), ink(0xE01E08), x), (1. - x) * (1. - q * q) * burn))
            });
            self.ball(on(0.), r, Ball::Fire, [0., 0.], 0., 1.);
        }
        let leap = during(t, 72.9, 75., 0.7);
        if leap > 0. {
            for i in 0..13 {
                let x = i as f32 / 6. - 1.;
                self.flame(v(1.04 * x * h.x, 1.04 * h.y), 0.075 * h.x, (0.24 + 0.34 * x * x + 0.1 * rnd(i, 9)) * h.y * leap, i);
            }
            self.embers(v(0., h.y), v(h.x, 1.3 * h.y), 50);
        }
    }

    /// The bowling lane along the hall: pins in evening dress, and a strike for every line that is left.
    fn bowling(&mut self, eye: &Eye, lane: f32) {
        let t = self.t;
        let (wood, gold) = (ink(0xE8B878), ink(GOLD));
        let end = mix(-1.4, 11.6, lane);
        for i in 0..9 {
            let x = -1.35 + 0.3 * i as f32;
            self.sheet(eye, 2, 9, |a, b| ([x + 0.3 * a, 0.01, mix(end, -1.6, b)], blend(blend(wood, ink(0x6A3A1A), 0.16 * rnd(i, 3) + 0.1), ink(0x2A1208), 0.5 * (0.5 - b).abs())));
        }
        for side in [-1.42, 1.42] {
            self.rail(eye, [[side, 0.03, end], [side, 0.03, -1.6]], 0.13, blend(gold, BLACK, 0.3));
            self.rail(eye, [[side, 0.05, end], [side, 0.05, -1.6]], 0.05, gold);
        }
        for i in 0..5 {
            let (x, z) = (-0.8 + 0.4 * i as f32, 3.4 - 0.5 * (i as f32 - 2.).abs());
            self.shape([[x, 0.02, z + 0.5], [x - 0.09, 0.02, z], [x + 0.09, 0.02, z]].map(|p| eye.on(p).0), ink(0x7A1A2A));
        }
        if lane < 1. {
            return;
        }
        // (Which roll it is: how long it runs, and when it began.)
        let rolls = [145.7, 147.8, 150.14, 152.2, 154.48];
        let k = rolls.iter().filter(|at| **at <= t).count().max(1) - 1;
        let since = t - rolls[k];
        let hit = since - 1.12;
        let side = if k % 2 == 0 { 1. } else { -1. };
        let mut pins: Vec<([f32; 3], usize)> = Vec::new();
        for row in 0..4 {
            pins.extend((0..=row).map(|i| ([0.52 * (i as f32 - 0.5 * row as f32), 0., 8.8 + 0.5 * row as f32], pins_of(row) + i)));
        }
        pins.reverse();
        let z = -1.8 + 10.4 * (since / 1.12);
        let ball = [0.7 * side * (PI * (since / 1.12).min(1.)).sin(), 0., z];
        let roll = |art: &mut Self| {
            let (p, s) = eye.on(ball);
            art.halo(p, v(0.6, 0.16) * s, a(BLACK, 0.6));
            art.ball(p - v(0., 0.42 * s), 0.42 * s, Ball::Bowling, [0.4 * side, -9. * since], 0., 1.);
        };
        for (at, i) in pins {
            // (Knocked over from the front row to the last one.)
            let gone = (hit - 0.05 * (at[2] - 8.8)).max(0.);
            let way = v(2. * rnd(i + 10 * k, 91) - 1. + 0.6 * at[0], 1.2 + 1.8 * rnd(i + 10 * k, 92));
            let down = 1. - smooth((since + 0.25 * (k == 0) as u8 as f32) / 0.25);
            let p = [at[0] + 3. * way.x * gone, (5.4 * way.y * gone - 9.8 * gone * gone).max(0.) + 3. * down, at[2] + 2.2 * gone];
            if gone < 0.9 {
                let (q, s) = eye.on(p);
                self.pin(q, 0.01 * s, (7. * way.x * gone).clamp(-1.9, 1.9), i, 1. - smooth((gone - 0.6) / 0.3));
            }
        }
        if z < 13. {
            roll(self);
        }
        if (0. ..0.7).contains(&hit) {
            let (p, s) = eye.on([0., 0.9, 9.2]);
            for i in 0..12 {
                let way = Vec2::angled(TAU * i as f32 / 12. + 0.3);
                self.line([p + way * s * (0.5 + 2.6 * hit), p + way * s * (0.9 + 4.2 * hit)], 0.09 * s * (1. - hit / 0.7), ink(SHINE));
            }
        }
    }

    /// A pin in tails: bow tie, buttons and a small top hat.
    fn pin(&mut self, at: Vec2, s: f32, turn: f32, k: usize, alpha: f32) {
        let mark = self.out.mark();
        let mut art = self.local(at, s);
        art.cast("M 0 -78 C 9 -78 12 -70 11 -62 C 10 -52 8 -48 11 -38 C 17 -24 18 -12 11 0 L 0 0 W", [-78., 0.], [ink(0xFFFDF4), ink(0xB8A8A0)]);
        art.cast("M 0 -30 C 4 -34 8 -40 10 -42 C 17 -24 18 -12 11 0 L 0 0 W", [-42., 0.], [ink(0x2A2638), ink(0x0C0A12)]);
        art.shape([v(-4., -40.), v(4., -40.), v(0., -20.)], ink(0xFFFDF4));
        for side in [-1., 1.] {
            art.shape([v(0., -43.), v(side * 7., -47.), v(side * 7., -39.)], ink(0xC8203A));
            art.dot(v(side * 3.6, -66.), 1.4, ink(0x1A1018));
        }
        art.line([v(-3., -59.), v(0., -57.6), v(3., -59.)], 1.3, ink(0x8A2A2A));
        if k % 2 == 0 {
            art.oval(v(0., -75.), v(12., 2.6), ink(0x14101C));
            art.rect(v(0., -84.), v(14., 17.), ink(0x1C1828));
            art.rect(v(0., -78.), v(14., 3.4), ink(0xC8203A));
        }
        let (pivot, turn) = (self.at(at - v(0., 36. * s)), Rot2::from_angle(turn));
        self.out.cut(mark, &[], &|_, p| pivot + turn * (p - pivot));
        if alpha < 1. {
            self.out.dim(mark, &|_| alpha);
        }
    }

    /// The biggest ball of all: the whole hall lies in a ball of glass, glitter falling on it, and then we are in it again.
    fn globe(&mut self, h: Vec2) {
        let t = self.t;
        let out = smooth((t - 123.) / 3.2) * smooth((131.9 - t) / 1.5);
        if out <= 0. {
            return;
        }
        let r = mix(2.6 * h.length(), 0.86 * h.y.min(1.08 * h.x), out.powf(0.35));
        let centre = v(0., -0.03 * h.y * out) + v(0., 0.03 * h.y) * (1.3 * t).sin() * out;
        let (mid, u) = (self.at(centre), self.u);
        let full = h.length() * u;
        self.out.sway(&|p| {
            let d = (p - mid) / full;
            let far = d.length().max(1e-4);
            // (A lens: the middle nearly as it was, the edges drawn in to the rim.)
            let bent = (0.5 * PI * (far * 1.15).min(1.)).sin() * r * u;
            mid + d / far * mix(far * full, bent, smooth(3. * out))
        });
        let dark = smooth(2.4 * out - 0.5);
        // (All about it the night, as a ring that leaves the ball free.)
        let (m, big) = (self.mid, 1.7 * h.length() * u);
        self.out.net(49, 3, &|x, y| {
            let way = Vec2::angled(TAU * x);
            let p = if y < 0.4 { mid + way * r * u } else if y < 0.8 { mid + way * r * u * 1.25 } else { m + way * big };
            (p, a(if y < 0.4 { ink(0x2A1A5A) } else if y < 0.8 { ink(0x160C34) } else { ink(0x060414) }, dark))
        });
        for i in 0..90 {
            let p = v(2. * rnd(i, 101) - 1., 2. * rnd(i, 102) - 1.) * h * 1.02;
            if (p - centre).length() > 1.03 * r {
                self.dot(p, 1. + 1.6 * rnd(i, 103), a(ink(0xFFF6E0), dark * (0.45 + 0.4 * (2. * t + i as f32).sin())));
            }
        }
        // Its foot of gold.
        let foot = centre + v(0., r);
        for (y, wide, c) in [(0.1, 0.62, 0x7A4A1A), (0.04, 0.54, GOLD), (-0.05, 0.42, 0x9A6420), (-0.09, 0.36, SHINE)] {
            self.oval(foot + v(0., y * r), v(wide, 0.09) * r, a(ink(c), dark));
        }
        self.ball(centre, r, Ball::Glass, [0.2 * t, 0.], 0., 1.);
        for i in 0..70 {
            let f = (rnd(i, 104) + 0.09 * t * (0.6 + 0.8 * rnd(i, 105))).fract();
            let p = v((2. * rnd(i, 106) - 1.) * 0.9 + 0.06 * (2. * t + i as f32).sin(), 2. * f - 1.) * r;
            if p.length() < 0.93 * r {
                self.dot(centre + p, (0.005 + 0.007 * rnd(i, 107)) * r, a([WHITE, ink(SHINE), ink(0xFFB0D8)][i % 3], dark * (0.55 + 0.45 * (5. * t + 3. * i as f32).sin())));
            }
        }
    }

    /// A surface in the hall: where each of its points is (metres) and in which colour.
    pub(super) fn sheet(&mut self, eye: &Eye, nx: usize, ny: usize, at: impl Fn(f32, f32) -> ([f32; 3], Color32)) {
        let (mid, u) = (self.mid, self.u);
        self.out.net(nx, ny, &|x, y| {
            let (p, c) = at(x, y);
            (mid + eye.on(p).0 * u, c)
        });
    }

    /// A line through points of the hall, `wide` metres thick.
    pub(super) fn rail<const N: usize>(&mut self, eye: &Eye, points: [[f32; 3]; N], wide: f32, c: Color32) {
        let s = points.iter().map(|p| eye.on(*p).1).sum::<f32>() / N as f32;
        self.line(points.map(|p| eye.on(p).0), wide * s, c);
    }

    /// An outline on the wall at `z`, filled, with a frame about it.
    fn opening(&mut self, eye: &Eye, z: f32, line: &[Vec2], fill: Color32, frame: f32, c: Color32) {
        let points: Vec<Pos2> = line.iter().map(|p| self.at(eye.on([p.x, p.y, z]).0)).collect();
        self.out.fill(&points, fill);
        let s = eye.on([0., 0., z]).1 * self.u;
        self.out.stroke(&points, false, frame * s, blend(c, BLACK, 0.45));
        self.out.stroke(&points, false, 0.5 * frame * s, c);
    }

    /// A column with its base and its golden capital, as wide as `r` on both sides.
    fn column(&mut self, eye: &Eye, [x, z]: [f32; 2], r: f32, high: f32) {
        let (light, dark) = (ink(MARBLE), ink(0x5E4038));
        // (The lamps hang in the middle of the hall: that side of it is lit.)
        let lit = -0.45 * x.signum();
        self.sheet(eye, 11, 4, |f, y| {
            let q = 2. * f - 1.;
            let flute = 0.09 * (q.asin() * 14.).cos();
            let tone = (1. - 0.62 * (q - lit).powi(2) + flute).clamp(0., 1.);
            ([x + q * r * (1. - 0.12 * y), mix(0.35, high - 0.5, y), z], blend(dark, light, tone * (0.72 + 0.28 * y)))
        });
        for (low, top, wide, c) in [(0., 0.18, 1.35, MARBLE), (0.18, 0.35, 1.16, GOLD), (high - 0.5, high - 0.12, 1.3, GOLD), (high - 0.12, high, 1.5, MARBLE)] {
            self.sheet(eye, 5, 2, |f, y| {
                let q = 2. * f - 1.;
                let flare = if c == GOLD && low > 1. { mix(0.72, 1., y) } else { 1. };
                ([x + q * r * wide * flare, mix(low, top, y), z], blend(blend(ink(c), BLACK, 0.55), ink(c), 1. - 0.7 * (q - lit).powi(2)))
            });
        }
        for side in [-1., 1.] {
            let (p, s) = eye.on([x + side * 1.05 * r, high - 0.2, z]);
            self.dot(p, 0.3 * r * s, ink(GOLD));
            self.dot(p, 0.14 * r * s, ink(0x7A4E1E));
        }
    }

    /// A velvet curtain drawn aside, from `x` to `x + wide`, gathered at two fifths of its height.
    fn curtain(&mut self, eye: &Eye, z: f32, x: f32, wide: f32, [low, top]: [f32; 2]) {
        let (light, dark, t) = (ink(0xE0405A), ink(0x3C0716), self.t);
        self.sheet(eye, 15, 9, |f, y| {
            let tied = 1. - 0.55 * (-(y - 0.62).powi(2) / 0.02).exp() - 0.12 * smooth((y - 0.62) / 0.3);
            let sway = 0.03 * wide.abs() * (0.8 * t + 5. * y + x).sin() * y;
            let fold = 0.5 + 0.5 * (f * 26. + 1.4 * y).sin();
            ([x + wide * f * tied + sway, mix(top, low, y), z], blend(dark, light, (0.18 + 0.7 * fold * (1. - 0.45 * y)).clamp(0., 1.)))
        });
        let tie = |f: f32| [x + 0.45 * wide * f, mix(top, low, 0.62), z];
        self.rail(eye, [tie(-0.06), tie(0.5), tie(1.1)], 0.09, ink(GOLD));
    }

    /// The hall itself: ceiling, walls, windows, the great stairs and the floor.
    fn hall(&mut self, eye: &Eye, h: Vec2) {
        let t = self.t;
        let (gold, wine, marble) = (ink(GOLD), ink(WINE), ink(MARBLE));
        self.wash(Vec2::ZERO, 2.2 * h, ink(0x2A0E1C), ink(0x1A0A14));
        // The ceiling: coffers between golden ribs, and a painted sky in its middle.
        let front = eye.at[2] + 1.2;
        self.sheet(eye, 13, 9, |x, y| {
            let p = [(2. * x - 1.) * WIDE, HIGH, mix(DEEP, front, y)];
            (p, blend(ink(0x3A1428), ink(0x8A4A44), (0.75 - 0.05 * p[0].abs() - 0.03 * (p[2] - 6.4).abs()).clamp(0., 1.)))
        });
        for i in 0..7 {
            let x = -9. + 3. * i as f32;
            self.rail(eye, [[x, HIGH, DEEP], [x, HIGH, front]], 0.2, blend(gold, BLACK, 0.45));
            self.rail(eye, [[x, HIGH - 0.05, DEEP], [x, HIGH - 0.05, front]], 0.07, gold);
        }
        for i in 0..6 {
            let z = DEEP - 2.9 * i as f32;
            self.rail(eye, [[-WIDE, HIGH, z], [WIDE, HIGH, z]], 0.2, blend(gold, BLACK, 0.45));
            self.rail(eye, [[-WIDE, HIGH - 0.05, z], [WIDE, HIGH - 0.05, z]], 0.07, gold);
            for k in 0..6 {
                let (p, s) = eye.on([-7.5 + 3. * k as f32, HIGH, z - 1.45]);
                self.oval(p, v(0.42, 0.16) * s, blend(gold, BLACK, 0.5));
                self.oval(p, v(0.2, 0.08) * s, gold);
            }
        }
        let fresco = |r: f32| -> Vec<Pos2> { (0..72).map(|i| { let d = Vec2::angled(TAU * i as f32 / 72.) * r; self.at(eye.on([3.9 * d.x, HIGH - 0.06, 6.4 + 3.4 * d.y]).0) }).collect() };
        let (rim, sky) = (fresco(1.), fresco(0.9));
        self.out.fill(&rim, gold);
        self.out.fill(&sky, ink(0x7FB2E0));
        for i in 0..9 {
            let d = Vec2::angled(2.4 * i as f32) * (0.25 + 0.45 * rnd(i, 3));
            let (p, s) = eye.on([3.9 * d.x + 0.3 * (0.1 * t + i as f32).sin(), HIGH - 0.06, 6.4 + 3.4 * d.y]);
            self.halo(p, v(1.3, 0.34) * s * (0.7 + 0.5 * rnd(i, 4)), a(ink(0xFFF4EA), 0.8));
        }
        // The side walls: panels, mirrors under arches, and columns before them.
        for side in [-1., 1.] {
            let x = side * WIDE;
            self.sheet(eye, 15, 9, |f, y| {
                let p = [x, HIGH * y, mix(DEEP, front, f)];
                (p, blend(ink(0x2A0A18), wine, (1.1 - 0.05 * (p[2] - 7.).abs() - 0.35 * (y - 0.6).abs()).clamp(0., 1.)))
            });
            for k in 0..4 {
                let z = 13.1 - 3.6 * k as f32;
                if z - 1.2 > front {
                    self.mirror(eye, x, z);
                    self.ancestor(eye, x, z, 2 * k + (side > 0.) as usize);
                }
            }
            self.rail(eye, [[x, 0.55, DEEP], [x, 0.55, front]], 0.09, gold);
            self.sheet(eye, 9, 3, |f, y| ([x - side * 0.3 * y, 7.3 + 0.55 * y, mix(DEEP, front, f)], blend(blend(marble, BLACK, 0.5), marble, y)));
            // (Golden balls run along over it.)
            self.sheet(eye, 9, 2, |f, y| ([x - side * 0.3, 7.85 + 0.55 * y, mix(DEEP, front, f)], blend(ink(0x3A1428), ink(0x8A4A44), 0.6 - 0.5 * y)));
            for i in 0..18 {
                let z = 14.7 - 0.9 * i as f32;
                if z > front {
                    let (p, s) = eye.on([x - side * 0.34, 8.12, z]);
                    self.dot(p, 0.15 * s, blend(gold, BLACK, 0.45));
                    self.dot(p - v(0.02, 0.02) * s, 0.12 * s, gold);
                    self.dot(p - v(0.05, 0.06) * s, 0.045 * s, ink(SHINE));
                }
            }
            self.rail(eye, [[x - side * 0.3, 7.85, DEEP], [x - side * 0.3, 7.85, front]], 0.1, gold);
        }
        // The end of the hall.
        let z = DEEP;
        self.sheet(eye, 13, 9, |x, y| {
            let p = v((2. * x - 1.) * WIDE, HIGH * y);
            ([p.x, p.y, z], blend(ink(0x2A0A18), wine, (1.05 - 0.05 * p.x.abs() - 0.5 * (y - 0.55).powi(2)).clamp(0., 1.)))
        });
        for i in 0..23 {
            for k in 0..9 {
                let (p, s) = eye.on([-8.8 + 0.8 * i as f32, 1.1 + 0.8 * k as f32 + if i % 2 == 0 { 0. } else { 0.4 }, z]);
                self.shape([p - v(0., 0.24) * s, p + v(0.12, 0.) * s, p + v(0., 0.24) * s, p - v(0.12, 0.) * s], a(ink(0xC04A5E), 0.34));
            }
        }
        for (x, foot, half, spring, rise) in [(-5.6, 0.95, 1.1, 4.6, 1.1), (5.6, 0.95, 1.1, 4.6, 1.1), (0., 2.7, 1.75, 5.1, 1.75)] {
            let line = arch(x, foot, half, spring, rise);
            self.opening(eye, z, &line, ink(NIGHT), 0.24, gold);
            let (p, s) = eye.on([x, foot + 0.4 * (spring - foot), z]);
            self.halo(p + v(0., 0.9) * s, v(1.1 * half, 1.6) * s, a(ink(0x3A56B0), 0.75));
            for i in 0..16 {
                let q = v(2. * rnd(i, 31) - 1., rnd(i, 32)) * v(0.86 * half, spring - foot) + v(x, foot);
                self.dot(eye.on([q.x, q.y, z]).0, (0.012 + 0.02 * rnd(i, 33)) * s, a(ink(0xFFF6DC), 0.55 + 0.4 * (2. * t + i as f32).sin()));
            }
            if x == 0. {
                let (moon, s) = eye.on([0.55, 5.5, z]);
                self.halo(moon, Vec2::splat(1.5 * s), a(ink(0xBFD0FF), 0.5));
                self.dot(moon, 0.42 * s, ink(0xFBF4E0));
                for (q, r) in [(v(-0.12, 0.05), 0.09), (v(0.14, -0.13), 0.07), (v(0.08, 0.17), 0.05)] {
                    self.dot(moon + q * s, r * s, ink(0xE2D8BE));
                }
            }
            for f in [-0.33, 0.33] {
                self.rail(eye, [[x + f * 2. * half * 0.5, foot, z], [x + f * 2. * half * 0.5, spring + 0.9 * rise, z]], 0.06, ink(0xD8C9AE));
            }
            for f in [0.33, 0.66, 1.] {
                let y = mix(foot, spring, f);
                self.rail(eye, [[x - half, y, z], [x + half, y, z]], 0.06, ink(0xD8C9AE));
            }
            if x != 0. {
                for side in [-1., 1.] {
                    self.curtain(eye, z, x + side * (half + 0.45), -side * 0.95 * half, [0.1, spring + rise + 0.25]);
                }
                for i in 0..5 {
                    let (p, s) = eye.on([x + (i as f32 - 2.) * 0.62, spring + rise + 0.2, z]);
                    self.oval(p, v(0.36, 0.42) * s, ink(0x8C1228));
                    self.oval(p - v(0., 0.1) * s, v(0.34, 0.32) * s, ink(VELVET));
                    self.dot(p + v(0.31, 0.12) * s, 0.06 * s, gold);
                }
                self.rail(eye, [[x - half - 0.6, spring + rise + 0.55, z], [x + half + 0.6, spring + rise + 0.55, z]], 0.14, gold);
            }
        }
        for x in [-7.7, -3.5, 3.5, 7.7] {
            self.column(eye, [x, z], 0.36, 7.2);
        }
        self.sheet(eye, 2, 3, |x, y| ([(2. * x - 1.) * WIDE, 7.2 + 0.6 * y, z], blend(blend(marble, BLACK, 0.5), marble, y)));
        self.rail(eye, [[-WIDE, 7.82, z], [WIDE, 7.82, z]], 0.12, gold);
        for i in 0..36 {
            let (p, s) = eye.on([-8.75 + 0.5 * i as f32, 7.3, z]);
            self.rect(p, v(0.2, 0.16) * s, blend(marble, ink(0x5E4038), 0.45));
        }
        self.floor(eye);
        self.stairs(eye);
        for side in [-1., 1.] {
            for k in 0..5 {
                self.column(eye, [side * (WIDE - 0.5), 14.9 - 3.6 * k as f32], 0.42, 7.3);
            }
        }
    }

    /// Marble in two colours, with a star of brass and stone in the middle, polished until the lamps stand in it.
    fn floor(&mut self, eye: &Eye) {
        let (cream, rose, gold) = (ink(0xA8744E), ink(0x74412E), ink(GOLD));
        let shine = |p: [f32; 2]| (0.95 - 0.022 * (p[1] - 6.4).abs() - 0.045 * p[0].abs()).clamp(0.2, 1.);
        for k in 0..12 {
            for i in 0..12 {
                let (x, z) = (-9. + 1.5 * i as f32, DEEP - 1.5 * (k + 1) as f32);
                let base = if (i + k) % 2 == 0 { cream } else { rose };
                self.sheet(eye, 2, 2, |a, b| {
                    let p = [x + 1.5 * a, (z + 1.5 * b).max(eye.at[2] + 0.6)];
                    ([p[0], 0., p[1]], blend(ink(0x140A10), base, shine(p)))
                });
            }
        }
        // (What stands along the walls shows in it once more, and the lamps in long streaks.)
        for side in [-1., 1.] {
            for k in 0..5 {
                let (x, z) = (side * (WIDE - 0.5), 14.9 - 3.6 * k as f32);
                self.sheet(eye, 5, 4, |f, y| ([x + (2. * f - 1.) * 0.44, -3. * y, z], a(ink(MARBLE), 0.24 * (1. - y).powi(2) * (1. - 0.6 * (2. * f - 1.).powi(2)))));
            }
        }
        for (x, z, r) in [(0., 6.4, 1.8), (-5.4, 10.4, 1.), (5.4, 10.4, 1.)] {
            let (p, s) = eye.on([x, 0., z]);
            self.halo(p, v(1.6 * r, 0.62 * r) * s, a(ink(0xFFDC9A), 0.5));
            self.halo(p, v(0.5 * r, 1.5 * r) * s, a(ink(0xFFF2CC), 0.35));
        }
        let ring = |r: f32| -> Vec<Pos2> { (0..72).map(|i| { let d = Vec2::angled(TAU * i as f32 / 72.) * r; self.at(eye.on([d.x, 0., 5.4 + d.y]).0) }).collect() };
        let rings = [3.5, 3.36, 3.2, 1.05].map(ring);
        for (line, c) in rings.iter().zip([gold, ink(0x2C1220), ink(0xD9C0A0), gold]) {
            self.out.fill(line, c);
        }
        for i in 0..16 {
            let (long, c) = if i % 2 == 0 { (3.1, ink(0x5C1A2C)) } else { (2.3, ink(0x9A6A3A)) };
            let way = TAU * i as f32 / 16.;
            let on = |a: f32, r: f32| { let d = Vec2::angled(way + a) * r; eye.on([d.x, 0., 5.4 + d.y]).0 };
            self.shape([on(0., 0.2), on(-0.32, 0.95), on(0., long)], c);
            self.shape([on(0., 0.2), on(0., long), on(0.32, 0.95)], blend(c, WHITE, 0.22));
        }
    }

    /// The great stairs with a red carpet, and golden globes on their posts.
    fn stairs(&mut self, eye: &Eye) {
        const STEPS: usize = 11;
        let (marble, gold) = (ink(MARBLE), ink(GOLD));
        let at = |i: usize| (i as f32 / STEPS as f32, DEEP - 4.4 + 3.5 * i as f32 / STEPS as f32, 2.5 * i as f32 / STEPS as f32);
        for i in (0..STEPS).rev() {
            let ((f, z, y), (_, z1, y1)) = (at(i), at(i + 1));
            let half = mix(3., 2.2, f);
            for (wide, tread, riser) in [(half, marble, blend(marble, ink(0x6A4A48), 0.55)), (0.62 * half, ink(0xD02038), ink(0x7A0E20))] {
                self.sheet(eye, 5, 2, |x, b| ([(2. * x - 1.) * wide, y1, mix(z1, z, b)], blend(tread, BLACK, 0.25 * (1. - b) + 0.12 * (2. * x - 1.).abs())));
                self.sheet(eye, 5, 2, |x, b| ([(2. * x - 1.) * wide, mix(y1, y, b), z], blend(riser, BLACK, 0.3 * b + 0.12 * (2. * x - 1.).abs())));
            }
            for side in [-1., 1.] {
                self.rail(eye, [[side * 0.62 * half, y1, z1], [side * 0.62 * half, y1, z], [side * 0.62 * half, y, z]], 0.05, gold);
            }
        }
        for side in [-1., 1.] {
            for i in 0..=STEPS {
                let (f, z, y) = at(i);
                let x = side * mix(3.12, 2.32, f);
                self.sheet(eye, 5, 5, |q, b| {
                    let r = 0.05 + 0.06 * (PI * b).sin() + 0.02 * (3. * PI * b).cos();
                    ([x + (2. * q - 1.) * r, y + 0.85 * b, z], blend(ink(0x6A4A3A), marble, 1. - 0.6 * (2. * q - 1. + 0.4 * side).powi(2)))
                });
            }
            let ((_, z0, y0), (_, z1, y1)) = (at(0), at(STEPS));
            self.rail(eye, [[side * 3.12, y0 + 0.9, z0], [side * 2.32, y1 + 0.9, z1], [side * 2.32, y1 + 0.9, DEEP]], 0.2, blend(marble, BLACK, 0.4));
            self.rail(eye, [[side * 3.12, y0 + 0.96, z0], [side * 2.32, y1 + 0.96, z1], [side * 2.32, y1 + 0.96, DEEP]], 0.1, marble);
            self.sheet(eye, 5, 2, |q, b| ([side * 3.12 + (2. * q - 1.) * 0.24, 1.2 * b, z0], blend(ink(0x6A4A3A), marble, 1. - 0.6 * (2. * q - 1. + 0.4 * side).powi(2))));
            let (p, s) = eye.on([side * 3.12, 1.46, z0]);
            self.dot(p, 0.28 * s, blend(gold, BLACK, 0.35));
            self.halo(p - v(0.08, 0.09) * s, Vec2::splat(0.24 * s), a(ink(SHINE), 0.95));
        }
    }

    /// Two rings of candles on chains of cut glass. `full` tells how finely it is made.
    fn chandelier(&mut self, eye: &Eye, [x, y, z]: [f32; 3], r: f32, full: f32) {
        let (t, gold) = (self.t, ink(GOLD));
        let (mid, s) = eye.on([x, y, z]);
        // (Seen from below: its rings are ovals.)
        let flat = ((y - eye.at[1]) / (z - eye.at[2])).abs() * 0.95;
        let sway = 0.02 * (0.7 * t + x).sin();
        let on = |ring: f32, way: f32, up: f32| mid + v(ring * way.cos() + sway * (1. - up), flat * ring * way.sin() - up) * s;
        self.halo(mid, Vec2::splat(4.4 * r * s), a(ink(0xFFB65A), 0.3));
        self.line([mid - v(0., (HIGH - y) * s), on(0., 0., 0.75 * r)], 0.06 * s, blend(gold, BLACK, 0.3));
        let beads = if full > 0.7 { 9 } else { 5 };
        let arms = if full > 0.7 { 16 } else { 10 };
        for half in [0, 1] {
            // (The far half of it first, then its stem, then the near half.)
            for i in 0..arms {
                let way = TAU * (i as f32 + 0.5) / arms as f32 + 0.05 * (0.3 * t).sin();
                if (way.sin() > 0.) == (half == 0) {
                    continue;
                }
                for (ring, up, low, drop) in [(0.62 * r, 0.55 * r, 0.16 * r, 0.42 * r), (r, 0., 0.3 * r, -0.62 * r)] {
                    let (from, to) = (on(ring, way, up), on(low, way, up + drop));
                    for k in 1..=beads {
                        let f = k as f32 / (beads + 1) as f32;
                        let p = from + (to - from) * f + v(0., 0.22 * r * (PI * f).sin()) * s * if drop > 0. { 0.8 } else { 0.35 };
                        let spark = (0.5 + 0.5 * (3.1 * t + 9.7 * i as f32 + 5.3 * k as f32).sin()).powi(6);
                        let b = (0.042 + 0.02 * spark) * r * s;
                        self.shape([p - v(0., 1.3 * b), p + v(b, 0.), p + v(0., 1.3 * b), p - v(b, 0.)], a(blend(ink(0xC8D8F0), WHITE, spark), 0.6 + 0.4 * spark));
                    }
                    if ring == r || i % 2 == 0 {
                        let foot = on(ring, way, up + 0.03 * r);
                        self.line([foot, foot - v(0., 0.2 * r) * s], 0.075 * r * s, ink(0xFFF3DC));
                        let tip = foot - v(0., 0.2 * r) * s;
                        self.halo(tip - v(0., 0.08 * r) * s, Vec2::splat(0.34 * r * s), a(ink(0xFFC05A), 0.55));
                        let high = 0.17 * r * (1. + 0.14 * (9. * t + 4. * i as f32).sin());
                        self.shape([tip + v(-0.035, 0.) * r * s, tip + v(-0.02, -0.07) * r * s, tip - v(0., high) * s, tip + v(0.02, -0.07) * r * s, tip + v(0.035, 0.) * r * s], ink(0xFFF0B4));
                        self.dot(foot, 0.055 * r * s, gold);
                    }
                }
            }
            for (ring, up) in [(0.62 * r, 0.55 * r), (r, 0.)] {
                let line: Vec<Pos2> = (0..=16).map(|i| self.at(on(ring, PI * (i as f32 / 16. + half as f32 + 1.), up))).collect();
                let u = self.u;
                self.out.stroke(&line, false, 0.1 * r * s * u, blend(gold, BLACK, 0.4));
                self.out.stroke(&line, false, 0.05 * r * s * u, ink(SHINE));
            }
            if half == 0 {
                self.line([on(0., 0., 0.95 * r), on(0., 0., -0.5 * r)], 0.12 * r * s, blend(gold, BLACK, 0.2));
                for (up, wide) in [(0.8, 0.13), (0.3, 0.19), (-0.1, 0.15)] {
                    self.dot(on(0., 0., up * r), wide * r * s, gold);
                }
                self.dot(on(0., 0., -0.72 * r), 0.15 * r * s, a(ink(0xDCE8FF), 0.9));
                self.gleam(on(0., 0., -0.76 * r), 0.26 * r * s, a(WHITE, 0.8));
            }
        }
    }
}
