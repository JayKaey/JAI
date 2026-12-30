//! Who and what comes to the ball of "Big Balls": every kind of ball, the couples on the floor, and
//! those who stand right before us (the host, the butler, the ladies and gentlemen who sing along).
use super::*;
use super::ball::{GOLD, SHINE};

/// What a ball is made of.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Ball { Pearl, Gold, Beach, Pool(u8), Basket, Tennis, Bowling, Wool, Glass, Bauble, Moon, Fire }

use Ball::*;

/// The kinds, for where many come at once.
pub(super) const ALL: [Ball; 12] = [Beach, Pool(8), Basket, Gold, Tennis, Wool, Pool(9), Bauble, Bowling, Pearl, Pool(3), Moon];

/// Coat or gown, its trimming, hair and skin.
type Wear = [u32; 4];
const GOWNS: [Wear; 9] = [
    [0x2FA58C, 0xFFE9B0, 0x4A2A1A, 0xF6CDA8], [0xE86A92, 0xFFF4E4, 0xD9A24A, 0xFAD8B8], [0x5B6FE0, 0xE8F0FF, 0x1E1420, 0xC98E62], [0xF2B632, 0xFFF6D8, 0x6A2A16, 0xF6CDA8],
    [0x9A5BD0, 0xF6E2FF, 0x2A1810, 0x8A5638], [0xF5EDE0, 0xE9B95A, 0xA8431E, 0xFAD8B8], [0xD23A3A, 0xFFE0B0, 0x20141A, 0xE9B890], [0x46B4E0, 0xFFFFFF, 0xE8C27A, 0xFAD8B8], [0xF08A4A, 0xFFF0D8, 0x3A2018, 0xB87850],
];
const COATS: [Wear; 5] = [[0x1D1A2C, 0xE9B95A, 0x2A1A12, 0xF2C49C], [0x2A2E5E, 0xE9E0D0, 0x6A4422, 0xE9B890], [0x3A1626, 0xE9B95A, 0x15101A, 0x9A6440], [0x17342E, 0xE9E0D0, 0xB4602A, 0xFAD8B8], [0x4A4652, 0xF4E6C8, 0xC9C2BC, 0xF2C49C]];

/// Somebody seen from the waist up: coat (light, dark), hair, and what they wear on the head and before the eye.
pub(super) struct Gent {
    pub coat: [u32; 2],
    pub hair: u32,
    pub hat: bool,
    pub glass: bool,
}

pub(super) const HOST: Gent = Gent { coat: [0x4A3AA8, 0x140F38], hair: 0x241612, hat: true, glass: true };
pub(super) const GUEST: Gent = Gent { coat: [0x2C8A6A, 0x08261E], hair: 0xB4602A, hat: false, glass: false };
pub(super) const BUTLER: Gent = Gent { coat: [0x3A3844, 0x0C0A12], hair: 0xB8B4B4, hat: false, glass: false };

/// How somebody stands: where the hands are, how wide the mouth is open, where the eyes look, how high the brows are, how far they lean.
#[derive(Clone, Copy)]
pub(super) struct Mien {
    pub hands: [Vec2; 2],
    pub open: f32,
    pub gaze: Vec2,
    pub brow: f32,
    pub lean: f32,
}

/// A point of a ball by how far up and how far round it lies.
fn place(up: f32, round: f32) -> [f32; 3] {
    [up.cos() * round.sin(), -up.sin(), up.cos() * round.cos()]
}

impl Art<'_> {
    /// A ball about `at`: turned by `spin` about its own axis, which leans by `roll`; pressed flat by
    /// `squash` (stretched below 0); lit as the hall is (`light`, 0-1).
    pub(super) fn ball(&mut self, at: Vec2, r: f32, what: Ball, [spin, roll]: [f32; 2], squash: f32, light: f32) {
        let form = r * v(1. + 0.5 * squash, 1. - squash);
        let ((ss, cs), lean, px) = (spin.sin_cos(), Rot2::from_angle(roll), r * self.u);
        if px < 0.6 {
            return;
        }
        let see = |[x, y, z]: [f32; 3]| (lean * v(x * cs + z * ss, y), z * cs - x * ss);
        // What is painted on it (what lies on its far side is drawn along its rim), and lines over it.
        let patch = |art: &mut Self, points: &[[f32; 3]], c: Color32| {
            let seen: Vec<_> = points.iter().map(|p| see(*p)).collect();
            if seen.iter().any(|p| p.1 > 0.04) {
                let line: Vec<Pos2> = seen.iter().map(|(p, z)| art.at(at + if *z < 0. { p.normalized() } else { *p } * form)).collect();
                art.out.fill(&line, c);
            }
        };
        let seam = |art: &mut Self, points: &[[f32; 3]], wide: f32, c: Color32| {
            let seen: Vec<_> = points.iter().map(|p| see(*p)).collect();
            for run in seen.chunk_by(|a, b| (a.1 > 0.) == (b.1 > 0.)).filter(|run| run[0].1 > 0. && run.len() > 1) {
                let line: Vec<Pos2> = run.iter().map(|(p, _)| art.at(at + *p * form)).collect();
                art.out.stroke(&line, false, wide * px, c);
            }
        };
        let spot = |up: f32, round: f32, r: f32| -> Vec<[f32; 3]> { (0..14).map(|i| { let d = Vec2::angled(TAU * i as f32 / 14.) * r; place(up + d.y, round + d.x / up.cos().max(0.2)) }).collect() };
        let fine = if px < 70. { 22 } else { 40 };
        let circle = |f: &dyn Fn(f32) -> [f32; 3]| -> Vec<[f32; 3]> { (0..=fine).map(|i| f(TAU * i as f32 / fine as f32)).collect() };
        let base = match what {
            Pearl => 0xFFF3E4, Gold => 0xE9A93A, Beach => 0xFFFDF4, Pool(8) => 0x1A1820, Pool(9) => 0xFFF9E6, Pool(_) => 0xC8202E, Basket => 0xE8762A, Tennis => 0xD6E83A,
            Bowling => 0x1C2A6A, Wool => 0xD8487A, Glass => 0xBFE6FF, Bauble => 0xC01A34, Moon => 0xD8D4C8, Fire => 0xFFB424,
        };
        let base = ink(base);
        if what == Fire {
            self.halo(at, Vec2::splat(2.1 * r), a(ink(0xFF6A14), 0.55));
        }
        self.oval(at, form, if what == Glass { a(base, 0.16) } else { base });
        match what {
            Beach => for (k, c) in [0xE8283A, 0xFFC21E, 0x2478E0].into_iter().enumerate() {
                let edge = |round: f32, down: bool| (0..=9).map(move |i| place(1.45 * if down { 1. - i as f32 / 4.5 } else { i as f32 / 4.5 - 1. }, round));
                let from = k as f32 * TAU / 3.;
                let leaf: Vec<_> = edge(from, true).chain(edge(from + TAU / 6., false)).collect();
                patch(self, &leaf, ink(c));
            },
            Pool(n) => {
                if n > 8 {
                    for k in 0..10 {
                        let (from, to) = (TAU * k as f32 / 10., TAU * (k as f32 + 1.03) / 10.);
                        patch(self, &[place(0.56, from), place(0.56, to), place(-0.56, to), place(-0.56, from)], ink(0xF2B21E));
                    }
                }
                for back in [0., PI] {
                    patch(self, &spot(0., back, 0.46), ink(0xFFFBF0));
                    let (p, z) = see(place(0., back));
                    if z > 0.55 && px > 9. {
                        let digit = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"][n as usize % 10];
                        self.label(Face::Bold, digit, at + p * form, 0.6 * r * z, ink(0x1A1418));
                    }
                }
            }
            Basket if px > 5. => {
                let dark = ink(0x2A120A);
                for f in [&|w: f32| [0., w.sin(), w.cos()] as [f32; 3], &|w: f32| [w.sin(), 0., w.cos()], &|w: f32| place(0.95 * w.cos(), 0.5 * PI + 0.75 * w.sin()), &|w: f32| place(0.95 * w.cos(), -0.5 * PI + 0.75 * w.sin())] as [&dyn Fn(f32) -> [f32; 3]; 4] {
                    seam(self, &circle(f), 0.055, dark);
                }
            }
            Tennis if px > 4. => seam(self, &circle(&|w| place(0.68 * (2. * w).sin(), w)), 0.09, ink(0xFFFFF0)),
            Bowling => {
                for k in 0..7 {
                    let way = 0.9 * k as f32;
                    seam(self, &(0..9).map(|i| place(1.2 * (way + 0.24 * i as f32).sin(), 2.1 * way + 0.12 * i as f32)).collect::<Vec<_>>(), 0.05, a(ink(0x6A8AE8), 0.5));
                }
                for (up, round) in [(0.5, -0.17), (0.5, 0.17), (0.14, 0.)] {
                    patch(self, &spot(up, round, 0.12), ink(0x05060E));
                }
            }
            Wool if px > 5. => for k in 0..15 {
                let (tilt, off) = (Rot2::from_angle(2.1 * k as f32), 0.62 * (2.6 * k as f32).sin());
                let wide = (1. - off * off).sqrt();
                let line = circle(&|w| { let q = tilt * v(wide * w.cos(), off); [q.x, q.y, wide * w.sin()] });
                seam(self, &line, 0.05, blend(ink(0x7A1238), ink(0xFFA8C8), rnd(k, 8)));
            },
            Bauble => {
                for k in 0..12 {
                    let (from, mid, to) = (TAU * k as f32 / 12., TAU * (k as f32 + 0.5) / 12., TAU * (k + 1) as f32 / 12.);
                    patch(self, &[place(-0.24, from), place(0.3, mid), place(-0.24, to), place(-0.42, mid)], ink(0xF6CE6A));
                }
                for up in [0.52, -0.58] {
                    seam(self, &circle(&|w| place(up, w)), 0.05, ink(0xFFE9A8));
                }
                let top = at + lean * v(0., -1.08) * form;
                self.dot(top, 0.17 * r, ink(0xD8A03A));
                self.rim(top + lean * v(0., -0.2) * form, Vec2::splat(0.12 * r), 0.05 * r, ink(0xD8A03A));
            }
            Moon => for k in 0..13 {
                let (up, round, wide) = (2.2 * rnd(k, 51) - 1.1, TAU * rnd(k, 52), 0.1 + 0.22 * rnd(k, 53));
                patch(self, &spot(up, round, wide), ink(0xB4AEA2));
                patch(self, &spot(up - 0.03, round + 0.03, 0.8 * wide), ink(0xC6C0B4));
            },
            _ => {}
        }
        // The light of the hall: the lamps above at the left, their glow come back from the floor.
        let (nx, ny) = if px < 14. { (13, 4) } else if px < 60. { (21, 6) } else if px < 200. { (41, 11) } else { (97, 13) };
        let (mid, u) = (self.mid, self.u);
        let rainbow = |x: f32| blend(blend(ink(0x7AD8FF), ink(0xFF9AE0), 0.5 + 0.5 * x.sin()), ink(0xFFF2A8), 0.35 + 0.35 * (1.7 * x + 1.).cos());
        self.out.net(nx, ny, &|x, y| {
            let (p, z) = (Vec2::angled(TAU * x) * (0.5 * PI * y).sin(), (0.5 * PI * y).cos());
            let lit = -0.42 * p.x - 0.62 * p.y + 0.66 * z;
            let c = match what {
                // (What it mirrors: the lamps above, a dark line where the walls stand, the floor below.)
                Gold => { let up = 2. * z * p.y + 0.12 * (5. * p.x + spin).sin(); if up < 0. { blend(ink(0x7A4412), ink(0xFFF3C4), smooth(-1.5 * up)) } else { blend(ink(0x4A2408), ink(0xF0A838), smooth(1.3 * up)) } }
                Glass => a(rainbow(5. * p.x + 3. * p.y + spin), 0.75 * (1. - z).powf(1.6)),
                Fire => blend(ink(0xFFF6B8), ink(0xFF4A0A), (1.25 * (1. - z) + 0.16 * (9. * p.x + 7. * p.y - 6. * self.t).sin()).clamp(0., 1.)),
                _ => {
                    let dark = 0.74 * smooth((0.6 - lit) / 1.2) + 0.2 * (1. - z).powi(3);
                    blend(a(ink(0x22060F), dark * if what == Pearl { 0.62 } else { 1. }), a(ink(0xFFB868), 0.34), smooth(1.4 * (p.y - 0.42) * (1.2 - z)) * 0.5)
                }
            };
            (mid + (at + p * form) * u, c)
        });
        if what != Fire {
            let shine = if matches!(what, Basket | Tennis | Wool | Moon) { 0.3 } else { 0.85 };
            self.halo(at + v(-0.36, -0.46) * form, 0.36 * form, a(WHITE, 0.7 * shine));
            if shine > 0.5 {
                if what == Glass && px > 40. {
                    // (A large glass shows the window it stands at: two bent panes of light along its edge.)
                    for (from, to, r0, r1, c) in [(3.45, 4.15, 0.78, 0.92, a(WHITE, 0.5)), (4.22, 4.5, 0.78, 0.92, a(WHITE, 0.4)), (0.5, 1.05, 0.88, 0.94, a(ink(0xFFE0B0), 0.35))] {
                        self.out.net(9, 2, &|x, y| (mid + (at + Vec2::angled(mix(from, to, x)) * mix(r0, r1, y) * form) * u, a(c, if y < 0.5 { 0.35 } else { 1. })));
                    }
                } else {
                    self.oval(at + v(-0.4, -0.5) * form, v(0.13, 0.09) * r, a(WHITE, if px > 200. { 0.7 } else { 0.95 }));
                    self.oval(at + v(0.42, 0.56) * form, v(0.12, 0.05) * r, a(ink(0xFFE0B0), 0.4));
                }
            }
        }
        if light < 1. {
            self.oval(at, form * 1.01, a(ink(0x12060E), 0.85 * (1. - light)));
        }
    }

    /// The ball of a thousand mirrors. Each shows its own piece of the hall, and flashes when it throws a lamp at us.
    pub(super) fn mirrors(&mut self, at: Vec2, r: f32, spin: f32, light: f32) {
        self.halo(at, Vec2::splat(2. * r), a(ink(0xCFE0FF), 0.42 * light));
        self.dot(at, r, ink(0x0C0E18));
        let rows = if r * self.u > 55. { 17 } else { 11 };
        for i in 0..rows {
            let up = |f: f32| PI * ((i as f32 + f) / rows as f32 - 0.5);
            let (low, high, mid) = (up(0.06), up(0.94), up(0.5));
            let round = (2.05 * rows as f32 * mid.cos()).round().max(4.);
            for k in 0..round as usize {
                let way = |f: f32| TAU * (k as f32 + f) / round + spin;
                let m = (way(0.5) + PI).rem_euclid(TAU) - PI;
                if m.abs() > 1.5 {
                    continue;
                }
                let on = |up: f32, f: f32| at + v(up.cos() * (m + TAU * (f - 0.5) / round).clamp(-0.5 * PI, 0.5 * PI).sin(), -up.sin()) * r;
                let z = mid.cos() * m.cos();
                let (x, y) = (2. * z * mid.cos() * m.sin(), -2. * z * mid.sin());
                let own = rnd(i * 41 + k, 6);
                let tone = (0.4 - 0.45 * y + 0.22 * (6. * x + 9. * own).sin()).clamp(0.05, 1.);
                let flash = (0.5 + 0.5 * (2.3 * self.t + 40. * own + 7. * m).sin()).powi(14);
                let c = blend(blend(ink(0x182238), blend(ink(0xBCD2F4), ink(0xFFDFA6), smooth(0.5 - 2. * y)), tone), WHITE, flash);
                self.shape([on(low, 0.06), on(low, 0.94), on(high, 0.94), on(high, 0.06)], c);
                if flash > 0.93 && z > 0.35 {
                    self.gleam(on(mid, 0.5), 0.3 * r * light, a(WHITE, (flash - 0.93) * 14.));
                }
            }
        }
        let (mid, u) = (self.mid, self.u);
        self.out.net(25, 7, &|x, y| { let p = Vec2::angled(TAU * x) * y; (mid + (at + p * r) * u, a(ink(0x0A0614), 0.55 * smooth(0.55 * p.length() + 0.35 * (p.x + p.y)) * y)) });
    }

    /// A couple who waltz, a centimetre to the unit, seen as `way` turns them; `fancy` puts them into fancy dress,
    /// `raise` lets them hold up a ball each instead of dancing.
    pub(super) fn couple(&mut self, k: usize, way: f32, step: f32, fancy: f32, raise: f32) {
        let (mut gown, mut coat) = (GOWNS[k % GOWNS.len()], COATS[k % COATS.len()]);
        if fancy > 0.5 {
            (gown, coat) = ([GOWNS[(k + 4) % 9][0], 0xFFD75A, gown[2], gown[3]], [[0xC22A4A, 0x1F8A8A, 0x7A3AC0, 0xE08A1E, 0x2A62C8][k % 5], 0xFFE08A, coat[2], coat[3]]);
        }
        let ball = |art: &mut Self, at: Vec2, i: usize| {
            art.line([at + v(0., 34.), at + v(0., 10.)], 6., ink(0xFFFDF6));
            art.ball(at - v(0., 6.), 13., ALL[(2 * k + i) % 12], [self_turn(k + i, step), 0.4], 0., 1.);
        };
        fn self_turn(k: usize, step: f32) -> f32 { step * (0.6 + 0.3 * (k % 3) as f32) }
        let apart = v(17. * way.cos() + 14. * raise * if way.cos() < 0. { -1. } else { 1. }, 0.);
        let hand = v(-47. * way.sin(), -139.);
        let arms = |art: &mut Self| {
            if raise < 0.5 {
                art.line([v(-1., 0.) * apart.x + v(-8. * way.sin(), -139.), hand * v(0.55, 1.) + v(0., 9.), hand], 7.5, blend(ink(coat[0]), WHITE, 0.12));
                art.line([apart + v(-8. * way.sin(), -135.), hand * v(0.6, 1.) + v(0., 5.), hand], 5.5, ink(0xFFF8EC));
                art.dot(hand, 4.6, ink(0xFFFDF6));
            }
        };
        let far = way.cos() > 0.;
        if far {
            arms(self);
        }
        for who in if way.sin() > 0. { [1, 0] } else { [0, 1] } {
            if who == 1 {
                self.lady(apart, gown, way - 0.5 * PI + raise * (0.5 * PI - way), step, fancy);
            } else {
                self.gentleman(-apart, coat, way + 0.5 * PI - raise * (way + 0.5 * PI), step, k % 3 == 0, fancy);
            }
            if raise > 0.02 {
                let up = 20. * raise + 4. * (2.6 * step + k as f32 + who as f32).sin();
                ball(self, if who == 1 { apart + v(13., -186. - up) } else { -apart + v(-13., -196. - up) }, who);
            }
        }
        if !far {
            arms(self);
        }
    }

    pub(super) fn lady(&mut self, at: Vec2, [gown, trim, hair, skin]: Wear, turn: f32, step: f32, fancy: f32) {
        let mut art = self.local(at, 1.);
        let (mid, u) = (art.mid, art.u);
        let (side, front) = turn.sin_cos();
        let (gown, trim, hair, skin) = (ink(gown), ink(trim), ink(hair), ink(skin));
        let (light, dark) = (blend(gown, WHITE, 0.34), blend(gown, ink(0x16040E), 0.7));
        let fold = move |q: f32| (6. * q.clamp(-1., 1.).asin() + 6. * turn).sin();
        let swing = 9. * (0.9 * step).sin();
        let skirt = move |q: f32, y: f32| v(q * (11. + 46. * y.powf(0.72)) * (1. + 0.04 * y * fold(q)) + swing * y * y, -103. + 97. * y + y * y * (6. * (1. - q * q).max(0.).sqrt() + 1.8 * fold(q)));
        art.oval(v(0.5 * swing, 0.), v(60., 9.), a(BLACK, 0.4));
        art.out.net(17, 7, &|x, y| {
            let q = 2. * x - 1.;
            let tone = 0.66 - 0.34 * (q + 0.35).powi(2) + 0.27 * fold(q) * (0.2 + 0.8 * y);
            (mid + skirt(q, y) * u, blend(dark, light, tone.clamp(0., 1.)))
        });
        for (y, wide, c) in [(0.5, 1.4, blend(trim, gown, 0.4)), (0.76, 2.2, trim), (0.98, 3.6, trim)] {
            let line: Vec<Pos2> = (0..=20).map(|i| mid + skirt(i as f32 / 10. - 1., y) * u).collect();
            art.out.stroke(&line, false, wide * u, c);
        }
        let broad = 0.74 + 0.26 * front.abs();
        art.out.net(7, 4, &|x, y| {
            let q = 2. * x - 1.;
            (mid + v(q * mix(11., 17., y.powf(0.8)) * broad, mix(-102., -142., y)) * u, blend(dark, light, (0.8 - 0.5 * (q + 0.3).powi(2)).clamp(0., 1.)))
        });
        art.line([v(-12., -103.5), v(0., -101.), v(12., -103.5)], 4.4, trim);
        if front < -0.1 {
            for s in [-1., 1.] {
                art.shape([v(0., -103.), v(s * 14., -111.), v(s * 15., -98.)], trim);
                art.line([v(0., -102.), v(s * 6., -84.), v(s * 8. + 0.3 * swing, -66.)], 3.6, trim);
            }
        }
        for s in [-1., 1.] {
            art.oval(v(s * 18. * broad, -137.), v(8.4, 8.), blend(dark, light, if s < 0. { 0.85 } else { 0.5 }));
        }
        art.line([v(0.4 * side, -140.), v(side, -151.)], 7.4, blend(skin, ink(0x7A3E22), 0.22));
        let head = v(1.5 * side, -161.);
        art.oval(head + v(-3.2 * side, -2.), v(10.6, 12.2), hair);
        art.dot(head + v(-9. * side, -11.5), 6.6, blend(hair, WHITE, 0.12));
        if front > -0.3 {
            let f = front.max(0.35);
            art.oval(head + v(3.2 * side, 2.), v(8.1 * (0.72 + 0.28 * f), 9.8), skin);
            art.shape([head + v(-9. * f + 2. * side, -1.), head + v(-6. * f + 3. * side, -9.5), head + v(2. * side, -10.5), head + v(7. * f + 3. * side, -8.5), head + v(9. * f + 2. * side, -1.), head + v(3. * f + 4. * side, -6.)], hair);
            for s in [-1., 1.] {
                art.dot(head + v(5.2 * side + s * 3.4 * f, 1.2), 1.25, ink(0x24141A));
                art.dot(head + v(5. * side + s * 4.8 * f, 5.), 1.9, a(ink(0xF0607A), 0.4));
            }
            art.line([head + v(5.4 * side - 2.2 * f, 7.6), head + v(5.6 * side, 8.3), head + v(5.4 * side + 2.2 * f, 7.6)], 1.7, ink(0xC41E3E));
            for i in -1..=1 {
                art.shape([head + v(2.5 * side + 4.2 * i as f32 * f - 2., -9.5), head + v(2.5 * side + 4.4 * i as f32 * f, -16. + 2.4 * (i as f32).abs()), head + v(2.5 * side + 4.2 * i as f32 * f + 2., -9.5)], ink(0xFFE08A));
            }
        }
        if fancy > 0.02 {
            for i in 0..4 {
                let up = (1.9 + 0.32 * i as f32) * fancy;
                art.line([head + v(-3. * side + 5., -6.), head + v(-3. * side + 11. * up.cos().abs() + 5., -12. * up), head + v(-3. * side + 3. + 8. * i as f32, -19. * up)], 4.4, blend(trim, gown, i as f32 / 4.));
            }
            if front > -0.1 {
                art.oval(head + v(5. * side, 1.), v(8., 3.6) * fancy, ink(0xFFD75A));
                for s in [-1., 1.] {
                    art.dot(head + v(5.2 * side + s * 3.4 * front, 1.2), 1.5, ink(0x18080E));
                }
            }
        }
    }

    pub(super) fn gentleman(&mut self, at: Vec2, [coat, trim, hair, skin]: Wear, turn: f32, step: f32, hat: bool, fancy: f32) {
        let mut art = self.local(at, 1.);
        let (mid, u) = (art.mid, art.u);
        let (side, front) = turn.sin_cos();
        let (coat, trim, hair, skin) = (ink(coat), ink(trim), ink(hair), ink(skin));
        let (light, dark, broad) = (blend(coat, WHITE, 0.3), blend(coat, ink(0x05030A), 0.62), 0.72 + 0.28 * front.abs());
        art.oval(Vec2::ZERO, v(22., 6.), a(BLACK, 0.4));
        for s in [-1., 1.] {
            let foot = v(s * 7. * broad + 9. * side * (step + s).sin(), -3. - 3.5 * (step + 1.6 * s).sin().max(0.));
            art.line([v(s * 5.6 * broad, -98.), v(s * 6.4 * broad + 5. * side, -52.), foot], 10.6, ink(0x100E18));
            art.line([v(s * 5.6 * broad - 2.6, -96.), v(s * 6.4 * broad + 5. * side - 2.6, -52.), foot - v(2.6, 2.)], 1.6, ink(0x4A4658));
            art.oval(foot + v(4.4 * side, 1.4), v(7., 3.4), ink(0x050409));
        }
        if front < 0.45 {
            for s in [-1., 1.] {
                art.shape([v(s * 1., -106.), v(s * 14. * broad, -106.), v(s * 11. * broad - 9. * side, -50.), v(s * 4. - 9. * side, -46.)], if s < 0. { coat } else { dark });
            }
        }
        art.out.net(7, 5, &|x, y| {
            let q = 2. * x - 1.;
            let half = mix(13.6, 22., smooth(1.1 * y)) * broad - 5. * (4. * (y - 1.) + 1.).max(0.).powi(2);
            (mid + v(q * half, mix(-96., -152., y)) * u, blend(dark, light, (0.72 - 0.5 * (q + 0.35).powi(2)).clamp(0., 1.)))
        });
        if front > 0.12 {
            let m = 7. * side;
            art.shape([v(m - 7.5 * front, -151.), v(m + 7.5 * front, -151.), v(m + 6. * front, -108.), v(m, -98.), v(m - 6. * front, -108.)], ink(0xFBF6EA));
            art.shape([v(m - 6.5 * front, -126.), v(m, -118.), v(m + 6.5 * front, -126.), v(m + 6. * front, -106.), v(m, -97.), v(m - 6. * front, -106.)], blend(trim, WHITE, 0.4));
            for s in [-1., 1.] {
                art.shape([v(m, -149.), v(m + s * 6. * front, -152.5), v(m + s * 6. * front, -145.5)], ink(0xFFFFFF));
                art.line([v(m + s * 8. * front, -151.), v(m + s * 7. * front, -108.)], 2.4, blend(dark, trim, 0.35));
            }
        }
        for s in [-1., 1.] {
            art.line([v(s * 20. * broad, -146.), v(s * 23. * broad, -122.), v(s * 17. * broad + 5. * side, -106.)], 8.4, if s < 0. { light } else { coat });
        }
        art.line([v(0.5 * side, -150.), v(side, -158.)], 9., blend(skin, ink(0x7A3E22), 0.3));
        let head = v(1.6 * side, -168.);
        art.oval(head + v(-1.6 * side, -2.), v(10.4, 12.), hair);
        if front > -0.3 {
            let f = front.max(0.35);
            art.oval(head + v(2.8 * side, 1.6), v(8.8 * (0.75 + 0.25 * f), 11.), skin);
            art.shape([head + v(-9.4 * f + 2. * side, -1.), head + v(-8. * f + side, -10.5), head + v(3. * side, -12.), head + v(8.4 * f + 2. * side, -9.5), head + v(9.6 * f + 2. * side, -1.), head + v(5. * f + 3. * side, -7.5), head + v(-4. * f + 3. * side, -6.)], hair);
            for s in [-1., 1.] {
                art.dot(head + v(5.4 * side + s * 3.6 * f, 1.), 1.25, ink(0x20141A));
                art.line([head + v(5.6 * side, 5.8), head + v(5.4 * side + s * 5. * f, 6.6)], 2.1, hair);
            }
            if fancy > 0.02 {
                art.oval(head + v(5. * side, 1.), v(8.8, 4.) * fancy, trim);
                for s in [-1., 1.] {
                    art.dot(head + v(5.4 * side + s * 3.6 * f, 1.), 1.6, ink(0x18080E));
                }
            }
        }
        if hat && fancy < 0.5 {
            art.oval(head + v(0., -9.), v(17., 3.8), ink(0x0A0810));
            art.shape([head + v(-10.4, -10.), head + v(-11.6, -33.), head + v(11.6, -33.), head + v(10.4, -10.)], ink(0x191622));
            art.line([head + v(-6., -13.), head + v(-6.8, -31.)], 2.4, ink(0x565068));
            art.line([head + v(-10.6, -13.), head + v(10.6, -13.)], 4.4, trim);
        } else if fancy > 0.02 {
            // (A jester's cap with bells.)
            for (i, x) in [-1., 0., 1.].into_iter().enumerate() {
                let tip = head + v(17. * x, -26. - 6. * (1. - f32::abs(x)) + 2. * (3. * step + i as f32).sin()) * fancy;
                art.shape([head + v(8. * x - 6., -8.), tip, head + v(8. * x + 6., -8.)], if i == 1 { trim } else { coat });
                art.dot(tip, 2.6, ink(0xFFE08A));
            }
        }
    }

    /// An arm in its sleeve from the shoulder to a hand, bent outwards, with cuff and glove.
    fn sleeve(&mut self, shoulder: Vec2, hand: Vec2, [light, dark]: [Color32; 2], wide: f32, glove: bool) {
        const LONG: [f32; 2] = [118., 112.];
        let out = shoulder.x.signum();
        let d = (hand - shoulder).length().clamp(20., LONG[0] + LONG[1] - 2.);
        let way = (hand - shoulder).normalized();
        let hand = shoulder + way * d;
        let open = ((LONG[0] * LONG[0] + d * d - LONG[1] * LONG[1]) / (2. * LONG[0] * d)).clamp(-1., 1.).acos();
        // (Of both ways to bend it the elbow that lies farther out and lower.)
        let elbow = [1., -1.].map(|s| shoulder + Rot2::from_angle(s * open) * way * LONG[0]).into_iter().max_by(|p, q| (p.x * out + 0.6 * p.y).total_cmp(&(q.x * out + 0.6 * q.y))).unwrap_or(hand);
        let along = |x: f32| { let (p, q) = (shoulder + (elbow - shoulder) * x, elbow + (hand - elbow) * x); p + (q - p) * x };
        // (The curve is pulled out to the elbow.)
        let at = |x: f32| along(x) + (elbow - along(0.5)) * 0.62 * (PI * x).sin().powi(2);
        // (It begins round, where it is sewn on.)
        const CAP: f32 = 0.13;
        let (start, first) = (at(0.), (at(0.05) - at(0.)).normalized());
        let past = |x: f32| ((x - CAP) / (1. - CAP)).max(0.);
        let round = |x: f32| (1. - (1. - x / CAP).max(0.).powi(2)).sqrt();
        self.limb(23, |x| if x < CAP { start - first * 1.1 * wide * (1. - x / CAP) } else { at(past(x)) }, |x| wide * mix(1.12, 0.72, past(x)) * round(x), [light, dark]);
        let fore = (hand - elbow).normalized();
        let wrist = hand - fore * 20.;
        self.line([wrist - fore * 12., wrist + fore * 3.], 1.5 * wide, blend(ink(0xFFFDF4), ink(0x9A90A0), 0.12));
        self.dot(wrist - fore * 5. + fore.rot90() * 0.4 * wide, 3.6, ink(GOLD));
        self.glove(hand, fore.angle(), out, glove);
    }

    /// A hand held open, its fingers a little spread, reaching along `turn`.
    fn glove(&mut self, at: Vec2, turn: f32, side: f32, glove: bool) {
        let (white, shade) = if glove { (ink(0xFFFCF2), ink(0xA89CA8)) } else { (ink(0xF2C49C), ink(0xA8683E)) };
        let turn = Rot2::from_angle(turn);
        let on = |x: f32, y: f32| at + turn * v(x, y * side);
        let fingers = [([(2., -9.), (19., -15.), (31., -13.)], 9.4), ([(4., -3.), (24., -6.), (38., -4.)], 9.8), ([(4., 3.5), (24., 3.), (37., 5.)], 9.4), ([(2., 9.), (18., 11.), (29., 13.)], 8.6), ([(-9., -9.), (-1., -23.), (11., -29.)], 9.8)];
        for (path, wide) in fingers {
            self.line(path.map(|(x, y)| on(x, y)), wide + 3., shade);
        }
        self.oval(on(-3., 0.), v(16.5, 16.5), shade);
        self.oval(on(-3.6, -0.6), v(14.8, 14.8), white);
        for (path, wide) in fingers {
            self.line(path.map(|(x, y)| on(x, y)), wide, white);
            self.dot(on(path[2].0, path[2].1), 0.5 * wide, white);
        }
        for y in [-4., 0., 4.] {
            self.line([on(-12., y), on(-3., 1.1 * y)], 1.3, shade);
        }
    }

    /// A gentleman from the waist up, the captain's size (his shoulders 196 above the origin, his chin at 206).
    pub(super) fn gent(&mut self, who: &Gent, m: Mien) {
        let t = self.t;
        let coat = who.coat.map(ink);
        let (gold, white, black) = (ink(GOLD), ink(0xFFFBF0), ink(0x0C0810));
        let lean = Rot2::from_angle(m.lean);
        let on = |x: f32, y: f32| lean * v(x, y);
        let put = |art: &mut Self, path: &'static str, side: f32, heights: [f32; 2], colours: [Color32; 2]| art.part(path, Vec2::ZERO, m.lean, v(side, 1.), heights, colours);
        put(self, "M 0 -196 C 34 -202 84 -192 114 -174 C 140 -154 144 -118 138 -70 C 132 -20 130 20 134 60 L 0 60 W", 1., [-196., 60.], coat);
        put(self, "M 0 -198 L 32 -196 L 44 -120 L 42 -20 L 36 60 L 0 60 W", 1., [-198., 60.], [ink(0xFFF2D2), ink(0xB08A5A)]);
        put(self, "M 0 -200 L 30 -198 L 33 -128 L 18 -92 L 0 -78 W", 1., [-200., -78.], [white, ink(0xC9C0CC)]);
        for i in 0..3 {
            self.dot(on(0., -166. + 28. * i as f32), 3.4, gold);
        }
        for i in 0..5 {
            self.dot(on(0., -58. + 25. * i as f32), 4.6, gold);
        }
        for side in [-1., 1.] {
            self.line([on(side * 33., -128.), on(side * 18., -92.), on(0., -78.)], 3., gold);
            put(self, "M 28 -199 L 66 -186 L 80 -140 L 62 -128 L 72 -112 L 46 -40 L 44 60 L 34 60 L 42 -30 Z", side, [-199., 60.], [blend(coat[0], WHITE, 0.2), coat[1]]);
            self.line([on(side * 66., -186.), on(side * 80., -140.), on(side * 62., -128.), on(side * 72., -112.), on(side * 46., -40.), on(side * 44., 60.)], 2.6, blend(gold, coat[1], 0.25));
        }
        let chain: Vec<Pos2> = (0..=12).map(|i| { let x = i as f32 / 12.; self.at(on(6. + 30. * x, -10. + 60. * x * (1. - x) + 6. * x)) }).collect();
        self.out.stroke(&chain, false, 3. * self.u, gold);
        // A carnation, and on the other side the star of some order.
        self.oval(on(82., -152.), v(7., 12.), ink(0x2A7A3A));
        for i in 0..9 {
            let p = on(80., -160.) + Vec2::angled(2.4 * i as f32) * 2.9 * (i as f32).sqrt();
            self.dot(p, 6.4, blend(ink(0xF0304A), ink(0x9A0E22), 0.1 * i as f32));
        }
        for i in 0..8 {
            let (c, way) = (on(-86., -96.), Vec2::angled(TAU * i as f32 / 8. + m.lean));
            self.shape([c + way.rot90() * 5., c + way * if i % 2 == 0 { 19. } else { 12. }, c - way.rot90() * 5.], if i % 2 == 0 { gold } else { ink(SHINE) });
        }
        self.dot(on(-86., -96.), 6., ink(0xC01A34));
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            self.sleeve(on(side * 116., -160.), m.hands[i], [blend(coat[0], WHITE, 0.12), coat[1]], 25., true);
        }
        for side in [-1., 1.] {
            put(self, "M 2 -210 L 24 -214 L 20 -196 L 0 -196 Z", side, [-214., -196.], [white, ink(0xD8D0DC)]);
            self.shape([on(0., -193.), on(side * 27., -204.), on(side * 30., -193.), on(side * 26., -181.)], ink(0xE6DEE4));
            self.line([on(side * 6., -194.), on(side * 24., -196.)], 1.6, ink(0xA8A0B0));
        }
        self.box_at(on(0., -193.), v(11., 13.), 3., white);
        // The head.
        let tilt = 0.6 * m.lean + 0.035 * (1.3 * t).sin() + 0.05 * m.gaze.x;
        let mut face = self.local(on(0., -262.) + v(4. * m.gaze.x, 1.5 * (2.1 * t).sin() + 3. * m.gaze.y), 1.);
        let head = Rot2::from_angle(tilt);
        let q = |x: f32, y: f32| head * v(x, y);
        let one = Vec2::splat(1.);
        let hair = ink(who.hair);
        let (skin, shade) = (ink(0xF6C8A0), ink(0xB06A48));
        for side in [-1., 1.] {
            face.oval(q(side * 48., 2.), v(9., 13.), blend(skin, shade, 0.4));
            face.part("M 24 -54 C 58 -52 62 -14 53 20 L 45 26 C 47 -4 42 -26 28 -34", Vec2::ZERO, tilt, v(side, 1.), [-54., 26.], [blend(hair, WHITE, 0.14), hair]);
        }
        face.part("M 0 -56 C 40 -56 50 -24 47 6 C 44 34 24 56 0 58 W", Vec2::ZERO, tilt, one, [-56., 58.], [skin, blend(skin, shade, 0.7)]);
        for side in [-1., 1.] {
            face.halo(q(side * 30., 13.), v(15., 11.), a(ink(0xF04A4A), 0.55));
        }
        // He sings with all of his mouth.
        let open = m.open;
        face.oval(q(0., 34. + 4. * open), v(13. + 3. * open, 2.4 + 13. * open), ink(0x4A0E16));
        if open > 0.15 {
            face.oval(q(0., 40. + 9. * open), v(9., 6. * open), ink(0xE0606A));
            face.box_at(q(0., 26.5 + 0.4 * open), v(18., 6. * open.min(0.8)), 2., ink(0xFFFDF4));
        }
        if who.glass {
            face.part("M 0 50 C 7 48 10 56 7 66 C 5 74 2 80 0 84 W", v(0., 9. * open), tilt, one, [48., 84.], [hair, blend(hair, WHITE, 0.2)]);
        }
        face.part("M 0 -14 C 9 -12 15 4 13 12 C 9 19 4 17 0 17 W", Vec2::ZERO, tilt, one, [-14., 18.], [blend(skin, WHITE, 0.2), blend(skin, ink(0xD0563A), 0.6)]);
        face.dot(q(-4., 6.), 3., a(WHITE, 0.5));
        let blink = smooth(((0.19 * t + 0.2).fract() - 0.5).abs() * 60.);
        for side in [-1., 1.] {
            let eye = q(side * 20., -12.);
            face.oval(eye, v(10.5, 9.5 * blink + 0.6), ink(0xFFFDF6));
            let look = eye + v(4.2 * m.gaze.x, 3. * m.gaze.y);
            if blink > 0.4 {
                face.dot(look, 5.2, ink(0x2E5E8A));
                face.dot(look, 2.7, black);
                face.dot(look - v(1.8, 2.), 1.5, WHITE);
            }
            let lid = [q(side * 8.5, -13.5), q(side * 14., -13. - 9. * blink), q(side * 24., -13.5 - 9. * blink), q(side * 31.5, -12.)];
            face.line(lid, 3., ink(0x3A1E1A));
            let up = 7. * m.brow * if side > 0. { 1. } else { 0.35 };
            face.line([q(side * 7., -26. - 0.5 * up), q(side * 19., -33. - up), q(side * 34., -25. - 0.8 * up)], 6.4, hair);
        }
        for side in [-1., 1.] {
            // The moustache, its ends curled with wax.
            if who.glass || who.hat {
                face.part("M 0 17 C 9 11 24 14 34 22 C 44 29 56 22 53 11 C 51 5 44 8 46 13 C 60 0 66 24 50 31 C 34 38 14 31 0 25", Vec2::ZERO, tilt, v(side, 1.), [8., 34.], [blend(hair, WHITE, 0.3), hair]);
            } else {
                face.part("M 0 18 C 10 13 24 17 32 27 C 22 29 10 28 0 25", Vec2::ZERO, tilt, v(side, 1.), [13., 29.], [blend(hair, WHITE, 0.24), hair]);
            }
        }
        if who.glass {
            let glass = q(20., -12.);
            face.oval(glass, Vec2::splat(16.), a(ink(0xDFF2FF), 0.2));
            face.rim(glass, Vec2::splat(16.6), 3.4, gold);
            face.line([glass + v(-8., 6.), glass + v(5., -10.)], 3., a(WHITE, 0.7));
            let cord: Vec<Pos2> = (0..=10).map(|i| { let x = i as f32 / 10.; face.at(glass + v(16. + 22. * x + 7. * (PI * x).sin() + 2. * (1.6 * t + 3. * x).sin(), 4. + 104. * x)) }).collect();
            face.out.stroke(&cord, false, 1.7 * face.u, black);
            let glint = (0.5 + 0.5 * (0.9 * t).sin()).powi(20);
            face.gleam(glass + v(9., -12.), 20. * glint, a(WHITE, glint));
        }
        if who.hat {
            let (mid, u) = (face.mid, face.u);
            let silk = coat.map(|c| blend(c, black, 0.55));
            face.out.net(13, 4, &|x, y| {
                let p = 2. * x - 1.;
                let (shine, second) = ((-(p + 0.42).powi(2) / 0.03).exp(), (-(p - 0.6).powi(2) / 0.01).exp());
                (mid + q(p * mix(46., 53., y), -50. - 104. * y - 5. * (1. - p * p) * (1. - 2. * y)) * u, blend(blend(silk[1], silk[0], 0.5 - 0.4 * p), ink(0xC8C0F0), 0.55 * shine + 0.25 * second))
            });
            face.oval(q(0., -154.), v(53., 7.5), blend(silk[0], WHITE, 0.16));
            face.out.net(11, 2, &|x, y| {
                let p = 2. * x - 1.;
                (mid + q(p * mix(46.6, 48., y), -51. - 21. * y - 5. * (1. - p * p)) * u, blend(ink(0xD0243C), ink(0x6A0A1A), (0.35 + 0.8 * p).clamp(0., 1.)))
            });
            face.part("M 0 -46 C 34 -46 62 -52 80 -68 C 86 -66 84 -58 76 -51 C 58 -38 30 -34 0 -34 W", Vec2::ZERO, tilt, one, [-68., -34.], [blend(silk[0], WHITE, 0.24), silk[1]]);
        } else {
            face.part("M -46 -18 C -56 -60 -30 -78 4 -76 C 40 -76 58 -52 48 -16 C 42 -40 26 -48 4 -46 C -14 -46 -34 -42 -46 -18 Z", Vec2::ZERO, tilt, one, [-78., -16.], [blend(hair, WHITE, 0.3), hair]);
            face.line([q(-14., -73.), q(-8., -60.), q(-10., -47.)], 2., blend(hair, black, 0.5));
        }
    }

    /// A lady from the waist up, as large as he is.
    pub(super) fn dame(&mut self, [gown, trim, hair, skin]: Wear, m: Mien) {
        let t = self.t;
        let (gown, trim, hair, skin) = (ink(gown), ink(trim), ink(hair), ink(skin));
        let (light, dark) = (blend(gown, WHITE, 0.3), blend(gown, ink(0x16040E), 0.66));
        let (gold, shade) = (ink(GOLD), blend(skin, ink(0x8A4A30), 0.5));
        let lean = Rot2::from_angle(m.lean);
        let on = |x: f32, y: f32| lean * v(x, y);
        let put = |art: &mut Self, path: &'static str, side: f32, heights: [f32; 2], colours: [Color32; 2]| art.part(path, Vec2::ZERO, m.lean, v(side, 1.), heights, colours);
        put(self, "M 0 -196 C 30 -192 62 -188 84 -172 C 92 -130 76 -80 62 -44 C 66 -10 92 20 128 60 L 0 60 W", 1., [-196., 60.], [light, dark]);
        for side in [-1., 1.] {
            self.line([on(side * 30., -170.), on(side * 26., -100.), on(side * 14., -40.)], 2.6, blend(dark, gown, 0.4));
            self.line([on(side * 10., -30.), on(side * 34., 10.), on(side * 60., 60.)], 3., blend(dark, gown, 0.3));
        }
        put(self, "M 0 -52 C 24 -52 46 -50 63 -46 L 65 -30 C 44 -34 22 -36 0 -36 W", 1., [-52., -30.], [blend(trim, WHITE, 0.3), blend(trim, dark, 0.3)]);
        put(self, "M 0 -240 L 15 -240 C 14 -214 20 -200 44 -190 C 30 -178 14 -174 0 -174 W", 1., [-240., -174.], [shade, skin]);
        // Lace about the shoulders, and her diamonds.
        for i in 0..11 {
            let x = i as f32 / 5. - 1.;
            let p = on(86. * x, -162. - 14. * x * x + 10. * (1. - x * x));
            self.oval(p, v(11., 12.), blend(trim, dark, 0.35));
            self.oval(p - v(0., 2.), v(9.4, 10.), blend(trim, WHITE, 0.3));
            self.rim(p, Vec2::splat(4.), 1.3, blend(trim, dark, 0.3));
        }
        for i in 0..9 {
            let x = i as f32 / 4. - 1.;
            let p = on(27. * x, -198. + 15. * (1. - x * x));
            let r = 5.4 - 2.4 * x.abs();
            self.shape([p - v(0., r), p + v(0.8 * r, 0.), p + v(0., 1.2 * r), p - v(0.8 * r, 0.)], blend(ink(0xBFE4FF), WHITE, rnd(i, 4)));
        }
        let glint = (0.5 + 0.5 * (1.3 * t).sin()).powi(12);
        self.gleam(on(0., -183.), 22. * glint, a(WHITE, glint));
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            self.sleeve(on(side * 92., -156.), m.hands[i], [ink(0xFFFDF6), ink(0xA89AA8)], 17., true);
            self.oval(on(side * 94., -160.), v(31., 33.), dark);
            self.oval(on(side * 92., -163.), v(28., 29.), if side < 0. { light } else { gown });
            for k in -1..=1 {
                self.line([on(side * 94. + 9. * k as f32, -188.), on(side * 94. + 15. * k as f32, -162.), on(side * 94. + 10. * k as f32, -134.)], 2., blend(dark, gown, 0.35));
            }
        }
        let tilt = 0.6 * m.lean + 0.045 * (1.2 * t + 1.).sin() + 0.05 * m.gaze.x;
        let mut face = self.local(on(0., -266.) + v(4. * m.gaze.x, 1.5 * (2. * t).sin()), 1.);
        let head = Rot2::from_angle(tilt);
        let q = |x: f32, y: f32| head * v(x, y);
        let one = Vec2::splat(1.);
        // Her hair is piled up high, two ringlets fall from it.
        let (lit, deep) = (blend(hair, WHITE, 0.26), blend(hair, BLACK, 0.4));
        face.part("M 0 -132 C 46 -132 70 -92 60 -52 C 66 -20 60 8 50 26 L 0 10 W", Vec2::ZERO, tilt, one, [-132., 26.], [lit, deep]);
        for (i, r) in [44., 31., 18.].into_iter().enumerate() {
            face.rim(q(-3. + 3. * i as f32, -92.), v(r, 0.72 * r), 2.6, blend(deep, lit, 0.4));
        }
        for side in [-1., 1.] {
            for i in 0..5 {
                let f = i as f32;
                face.oval(q(side * (50. - 1.5 * f) + 2.4 * (1.7 * t + f).sin(), 22. + 13. * f), v(10. - 0.9 * f, 8.), if i % 2 == 0 { lit } else { hair });
            }
        }
        face.part("M 0 -54 C 36 -54 46 -26 43 4 C 40 30 22 52 0 57 W", Vec2::ZERO, tilt, one, [-54., 57.], [blend(skin, WHITE, 0.12), blend(skin, shade, 0.5)]);
        face.part("M 0 -58 C 34 -60 52 -30 46 4 C 42 -18 28 -34 0 -40 W", Vec2::ZERO, tilt, one, [-60., 4.], [lit, hair]);
        for side in [-1., 1.] {
            face.halo(q(side * 26., 17.), v(14., 10.), a(ink(0xF0506A), 0.5));
            let drop = q(side * 47., 26.) + v(1.6 * (2. * t).sin(), 0.);
            face.line([q(side * 46., 12.), drop], 1.6, gold);
            face.shape([drop, drop + v(5., 9.), drop + v(0., 20.), drop + v(-5., 9.)], ink(0xBFE4FF));
        }
        let open = m.open;
        face.part("M 0 27 C 4 24 9 24 17 31 C 10 41 5 42 0 42 W", v(0., 3. * open), tilt, v(1., 1. + 0.5 * open), [24., 42.], [ink(0xE0304E), ink(0x9A1230)]);
        if open > 0.12 {
            face.oval(q(0., 34. + 8. * open), v(9., 9. * open), ink(0x4A0A18));
            face.box_at(q(0., 30. + 4. * open), v(12., 4. * open), 1.5, ink(0xFFFDF6));
        }
        face.line([q(-3., 8.), q(0., 15.), q(4., 14.)], 2.4, shade);
        face.dot(q(23., 26.), 1.9, ink(0x3A1A1A));
        let blink = smooth(((0.17 * t + 0.6).fract() - 0.5).abs() * 60.);
        for side in [-1., 1.] {
            let eye = q(side * 18.5, -8.);
            face.oval(eye, v(10., 8.5 * blink + 0.6), ink(0xFFFDF6));
            let look = eye + v(4. * m.gaze.x, 3. * m.gaze.y);
            if blink > 0.4 {
                face.dot(look, 5.4, ink(0x3A7A4A));
                face.dot(look, 2.8, ink(0x100A10));
                face.dot(look - v(1.8, 2.), 1.6, WHITE);
            }
            face.line([q(side * 7., -8.), q(side * 13., -9. - 8. * blink), q(side * 23., -9. - 8.6 * blink), q(side * 32., -11. - 3. * blink)], 3.4, ink(0x1E1016));
            for i in 0..3 {
                let x = 17. + 6. * i as f32;
                face.line([q(side * x, -10. - 8.4 * blink), q(side * (x + 4.), -17. - 8. * blink)], 1.7, ink(0x1E1016));
            }
            face.line([q(side * 8., -27. - 3. * m.brow), q(side * 19., -33. - 6. * m.brow), q(side * 32., -27. - 4. * m.brow)], 3.4, blend(hair, deep, 0.4));
        }
        // The tiara.
        for i in 0..7 {
            let x = i as f32 / 3. - 1.;
            let (foot, high) = (q(42. * x, -46. - 15. * (1. - x * x)), 13. + 17. * (1. - x.abs()));
            face.shape([foot + v(-7., 3.), foot + v(0., -high), foot + v(7., 3.)], if i % 2 == 0 { ink(SHINE) } else { gold });
            face.dot(foot - v(0., high + 1.), 2.8, ink(0xE4F4FF));
        }
    }
}
