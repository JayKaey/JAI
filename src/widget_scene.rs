//! The small drawings a widget can hold: a fireplace, an aquarium, the planets as they stand today … Each is light in a
//! rectangle that moves by the clock on the wall, so that every screen shows the same moment of it.

use crate::holo::{self, a, lit, mix, Face, Light};
use chrono::{Datelike, Timelike, Utc};
use eframe::egui::{pos2, vec2, Align2, Color32, Painter, Pos2, Rect};
use std::f32::consts::{PI, TAU};

/// A number of its own for every `n`, from 0 to 1.
fn chance(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x = (x ^ (x >> 15)).wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 13)).wrapping_mul(0xc2b2_ae35);
    ((x ^ (x >> 16)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Seconds that go on, small enough for a precise sine.
fn clock() -> f32 {
    (Utc::now().timestamp_millis().rem_euclid(3_600_000)) as f32 / 1000.0
}

/// Whether it moves by itself (the planets stand still for a day).
pub fn moves(scene: &str) -> bool {
    !scene.is_empty() && scene != "solar"
}

pub fn paint(p: &Painter, r: Rect, scene: &str, tone: Color32) {
    let (t, now) = (holo::theme(), clock());
    let deep = mix(tone, t.deep(), if tone == t.accent() { 1.0 } else { 0.35 });
    let brush = Brush { r, k: r.width() / 208.0, now, tone, deep, hot: mix(tone, t.hot(), 0.7), ink: t.ink() };
    match scene {
        "solar" => brush.solar(p),
        "aquarium" => brush.aquarium(p),
        "fire" => brush.fire(p),
        "rainfall" => brush.rainfall(p),
        "snowfall" => brush.snowfall(p),
        "stars" => brush.stars(p),
        "matrix" => brush.matrix(p),
        "hourglass" => brush.hourglass(p),
        "waves" => brush.waves(p),
        "galaxy" => brush.galaxy(p),
        "fireworks" => brush.fireworks(p),
        "dna" => brush.dna(p),
        "globe" => brush.globe(p),
        "lava" => brush.lava(p),
        _ => {}
    }
}

struct Brush {
    r: Rect,
    k: f32,
    now: f32,
    tone: Color32,
    deep: Color32,
    hot: Color32,
    ink: Color32,
}

impl Brush {
    /// The place at these shares of the rectangle.
    fn at(&self, x: f32, y: f32) -> Pos2 {
        pos2(self.r.left() + self.r.width() * x, self.r.top() + self.r.height() * y)
    }

    fn hair(&self, p: &Painter) -> f32 {
        self.k.max(holo::px(p))
    }

    /// The planets where they stand today, seen from above and aside; the way out is drawn shorter than it is.
    fn solar(&self, p: &Painter) {
        // (Mean longitude on 1 January 2000 at noon in degrees, the days of one turn, how large it is drawn.)
        const PLANETS: [(&str, f64, f64, f32); 8] = [("Me", 252.25, 87.969, 1.5), ("V", 181.98, 224.701, 2.2), ("E", 100.47, 365.256, 2.3), ("Ma", 355.43, 686.98, 1.8), ("J", 34.4, 4332.59, 4.2), ("S", 49.94, 10_759.2, 3.6), ("U", 313.23, 30_685.4, 2.8), ("N", 304.88, 60_189.0, 2.8)];
        let days = Utc::now().timestamp() as f64 / 86_400.0 - 10_957.5;
        let middle = self.r.center();
        let (wide, flat) = (self.r.width() * 0.485, self.r.height() * 0.47 / (self.r.width() * 0.485));
        let mut light = Light::new(p);
        let place = |share: f32, turn: f32| middle + vec2(turn.cos(), -turn.sin() * flat) * wide * share;
        for (n, (_, from, turn, size)) in PLANETS.iter().enumerate() {
            let share = 0.17 + 0.83 * n as f32 / 7.0;
            let way: Vec<Pos2> = (0..72).map(|s| place(share, s as f32 / 72.0 * TAU)).collect();
            light.strip(&way, true, self.hair(p) * 0.8, a(self.ink, 0.16));
            let at = ((from + 360.0 * days / turn).rem_euclid(360.0) as f32).to_radians();
            // (What it has just come from glows after it.)
            let trail: Vec<Pos2> = (0..=16).map(|s| place(share, at - s as f32 * 0.04)).collect();
            let fades: Vec<Color32> = (0..=16).map(|s| lit(self.tone, 0.55 * (1.0 - s as f32 / 16.0))).collect();
            light.ribbon(&trail, &fades, false, 1.3 * self.k);
            let colour = if n == 2 { self.hot } else { mix(self.tone, self.ink, 0.45) };
            light.spark(place(share, at), size * 2.6 * self.k, lit(colour, 0.55));
        }
        light.spark(middle, 15.0 * self.k, lit(self.tone, 0.9));
        light.spark(middle, 6.0 * self.k, lit(self.hot, 1.0));
        light.paint(p);
        p.circle_filled(middle, 3.6 * self.k, self.hot);
        for (n, (name, from, turn, size)) in PLANETS.iter().enumerate() {
            let at = place(0.17 + 0.83 * n as f32 / 7.0, ((from + 360.0 * days / turn).rem_euclid(360.0) as f32).to_radians());
            p.circle_filled(at, size * self.k, if n == 2 { self.hot } else { mix(self.tone, self.ink, 0.45) });
            if n > 1 {
                // (Its first letter towards the middle, so that none runs out of the frame.)
                let in_ = (middle - at).normalized() * (size + 6.5) * self.k;
                holo::text(p, at + in_, Align2::CENTER_CENTER, Face::Mono, name, 8.0 * self.k.max(1.0), a(self.ink, 0.75));
            }
        }
    }

    fn aquarium(&self, p: &Painter) {
        let mut light = Light::new(p);
        // Light from above, plants below.
        for n in 0..4u32 {
            let x = chance(n + 40) * 0.8 + 0.1 + 0.03 * (self.now * 0.2 + n as f32).sin();
            light.sheet(&[self.at(x - 0.03, 0.0), self.at(x - 0.14, 0.9)], &[self.at(x + 0.03, 0.0), self.at(x + 0.02, 0.9)], &[lit(self.tone, 0.07), Color32::TRANSPARENT], &[lit(self.tone, 0.05), Color32::TRANSPARENT]);
        }
        for n in 0..9u32 {
            let (x, long) = ((n as f32 + 0.3 + 0.5 * chance(n)) / 9.0, 0.18 + 0.26 * chance(n + 9));
            let stem: Vec<Pos2> = (0..=9).map(|s| { let up = s as f32 / 9.0; self.at(x + 0.022 * up * (self.now * 0.8 + n as f32 * 1.7 + up * 3.0).sin(), 1.0 - long * up) }).collect();
            let fades: Vec<Color32> = (0..=9).map(|s| a(self.deep, 0.65 - 0.5 * s as f32 / 9.0)).collect();
            light.ribbon(&stem, &fades, false, 2.0 * self.k);
        }
        for n in 0..6u32 {
            let (speed, size) = (0.018 + 0.03 * chance(n + 60), (7.0 + 9.0 * chance(n + 70)) * self.k);
            let way = if n % 2 == 0 { 1.0 } else { -1.0 };
            // (On past the edge, so that none vanishes in sight.)
            let along = (self.now * speed + chance(n + 80)).rem_euclid(1.0) * 1.3 - 0.15;
            let m = self.at(if way > 0.0 { along } else { 1.0 - along }, 0.16 + 0.56 * chance(n + 90) + 0.03 * (self.now * 0.7 + n as f32).sin());
            let beat = (self.now * (5.0 + 3.0 * chance(n)) + n as f32).sin();
            let colour = if n % 3 == 0 { self.hot } else { self.tone };
            let edge = |up: f32| (0..=12).map(|s| { let along = s as f32 / 12.0; m + vec2(way * size * (1.0 - 2.0 * along), up * size * 0.42 * (along * PI).sin().powf(0.7) + size * 0.05 * beat * along) }).collect::<Vec<_>>();
            let tail = m - vec2(way * size, -size * 0.05 * beat);
            light.sheet(&edge(-1.0), &edge(1.0), &[lit(colour, 0.32)], &[lit(colour, 0.10)]);
            light.sheet(&[tail, tail - vec2(way * size * 0.55, size * (0.42 - 0.12 * beat))], &[tail, tail - vec2(way * size * 0.55, -size * (0.42 + 0.12 * beat))], &[lit(colour, 0.35), lit(colour, 0.12)], &[lit(colour, 0.35), lit(colour, 0.12)]);
            light.strip(&edge(-1.0), false, self.hair(p), a(colour, 0.95));
            light.strip(&edge(1.0), false, self.hair(p), a(colour, 0.6));
            light.spark(m + vec2(way * size * 0.62, -size * 0.10), 2.2 * self.k, lit(self.ink, 1.0));
        }
        for n in 0..14u32 {
            let up = (self.now * (0.05 + 0.06 * chance(n + 20)) + chance(n + 30)).rem_euclid(1.0);
            let m = self.at(0.08 + 0.84 * chance(n + 10) + 0.012 * (self.now * 2.0 + n as f32).sin(), 1.0 - up);
            light.ring(m, (0.8 + 1.8 * chance(n + 50)) * self.k, self.hair(p) * 0.8, a(self.ink, 0.45 * (1.0 - up)));
        }
        light.paint(p);
    }

    /// Glowing gas over the embers of three logs.
    fn fire(&self, p: &Painter) {
        let mut light = Light::new(p);
        let foot = 0.88;
        for n in 0..130u32 {
            let life = 0.9 + 0.8 * chance(n);
            let age = (self.now / life + chance(n + 200)).rem_euclid(1.0);
            // (Each time it comes up elsewhere.)
            let turn = (self.now / life + chance(n + 200)).floor() as u32;
            let from = chance(n * 31 + turn * 7) + chance(n * 17 + turn * 13) - 1.0;
            let sway = 0.05 * (self.now * 3.1 + n as f32 * 0.7 + age * 4.0).sin() * age;
            let m = self.at(0.5 + from * 0.30 * (1.0 - age * 0.72) + sway, foot - age.powf(0.85) * (0.74 - 0.55 * from.abs()));
            let size = (15.0 * (1.0 - age).powf(0.8) + 2.0) * self.k;
            let colour = if age < 0.28 { mix(self.hot, self.tone, age / 0.28) } else { mix(self.tone, self.deep, (age - 0.28) / 0.72) };
            light.spark(m, size, lit(colour, 0.34 * (1.0 - age).powf(1.2)));
        }
        for n in 0..9u32 {
            let age = (self.now * (0.22 + 0.2 * chance(n + 500)) + chance(n + 510)).rem_euclid(1.0);
            light.spark(self.at(0.5 + (chance(n + 520) - 0.5) * (0.4 + 0.4 * age) + 0.03 * (self.now * 2.0 + n as f32).sin(), foot - 0.9 * age), 1.7 * self.k, lit(self.hot, 1.0 - age));
        }
        for (x0, y0, x1, y1) in [(0.20, 0.97, 0.72, 0.86), (0.28, 0.86, 0.80, 0.97), (0.18, 0.955, 0.82, 0.955)] {
            light.seg(self.at(x0, y0), self.at(x1, y1), 6.5 * self.k, a(self.deep, 0.30));
            light.seg(self.at(x0, y0), self.at(x1, y1), 1.4 * self.k, a(mix(self.deep, self.hot, 0.35 + 0.15 * (self.now * 1.3 + x0 * 9.0).sin()), 0.9));
        }
        light.paint(p);
    }

    fn rainfall(&self, p: &Painter) {
        let mut light = Light::new(p);
        let floor = 0.84;
        for n in 0..70u32 {
            let far = chance(n);
            let speed = 0.75 + 0.75 * far;
            let beat = self.now * speed + chance(n + 100);
            let (fall, turn) = (beat.rem_euclid(1.0) * 1.25, beat.floor() as u32);
            let x = chance(n * 13 + turn * 5);
            let ends = floor + 0.13 * far;
            let y = fall.min(1.0) * ends;
            if fall < 1.0 {
                light.ribbon(&[self.at(x + 0.008, (y - 0.05 - 0.09 * far).max(0.0)), self.at(x, y)], &[Color32::TRANSPARENT, a(mix(self.tone, self.ink, 0.8), 0.25 + 0.6 * far)], false, self.hair(p) * (0.7 + 0.5 * far));
            } else {
                // Where it falls a ring runs out over the water.
                let out = (fall - 1.0) / 0.25;
                let m = self.at(x, ends);
                let ring: Vec<Pos2> = (0..24).map(|s| m + vec2((s as f32 / 24.0 * TAU).cos(), (s as f32 / 24.0 * TAU).sin() * 0.28) * (1.0 + 10.0 * far * out + 3.0) * self.k).collect();
                light.strip(&ring, true, self.hair(p) * 0.8, a(mix(self.tone, self.ink, 0.6), 0.75 * (1.0 - out)));
            }
        }
        light.sheet(&[self.at(0.0, floor), self.at(1.0, floor)], &[self.at(0.0, 1.0), self.at(1.0, 1.0)], &[lit(self.ink, 0.0)], &[lit(self.ink, 0.07)]);
        light.paint(p);
    }

    fn snowfall(&self, p: &Painter) {
        let mut light = Light::new(p);
        let hill = |x: f32| 0.90 - 0.05 * (x * 5.0 + 0.6).sin() - 0.025 * (x * 11.0).sin();
        for n in 0..90u32 {
            let near = chance(n).powi(2);
            let y = (self.now * (0.05 + 0.10 * near) + chance(n + 100)).rem_euclid(1.0);
            let x = (chance(n + 200) + 0.05 * near * (self.now * 0.6 + n as f32).sin() + 0.012 * self.now * near).rem_euclid(1.0);
            if y < hill(x) {
                light.spark(self.at(x, y), (0.9 + 2.6 * near) * self.k, lit(self.ink, 0.35 + 0.6 * near));
            }
        }
        let (top, foot): (Vec<Pos2>, Vec<Pos2>) = (0..=40).map(|s| s as f32 / 40.0).map(|x| (self.at(x, hill(x)), self.at(x, 1.0))).unzip();
        light.sheet(&top, &foot, &[lit(self.ink, 0.20)], &[lit(self.ink, 0.04)]);
        light.strip(&top, false, self.hair(p), a(self.ink, 0.75));
        light.paint(p);
    }

    /// Through the stars.
    fn stars(&self, p: &Painter) {
        let mut light = Light::new(p);
        let middle = self.r.center();
        for n in 0..130u32 {
            let beat = self.now * 0.16 + chance(n);
            let (z, turn) = (1.0 - beat.rem_euclid(1.0), beat.floor() as u32);
            let angle = chance(n * 7 + turn * 3) * TAU;
            let out = (0.05 + 0.95 * chance(n * 11 + turn)) * self.r.width() * 0.16;
            let place = |z: f32| middle + vec2(angle.cos(), angle.sin()) * out / z.max(0.04);
            let near = 1.0 - z;
            let colour = if n % 5 == 0 { self.tone } else { self.ink };
            light.ribbon(&[place(z + 0.05 + 0.03 * near), place(z)], &[Color32::TRANSPARENT, a(colour, (near * 1.3).min(1.0))], false, self.hair(p) * (0.6 + 1.1 * near));
        }
        light.paint(p);
    }

    /// Letters and figures that rain.
    fn matrix(&self, p: &Painter) {
        const SIGNS: &[u8] = b"0123456789JAIXYZ<>+=:*#%$";
        let (wide, high) = (11.0 * self.k, 11.5 * self.k);
        let (columns, rows) = ((self.r.width() / wide) as u32, (self.r.height() / high) as i32);
        let trail = 8;
        for c in 0..columns {
            let head = ((self.now * (4.0 + 5.0 * chance(c)) + chance(c + 50) * 60.0) as i32).rem_euclid(rows + trail + 6);
            for back in 0..trail {
                let row = head - back;
                if !(0..rows).contains(&row) {
                    continue;
                }
                // (Each sign stays for a while, and then is another.)
                let sign = SIGNS[(chance(c * 97 + row as u32 * 31 + (self.now * 1.3 + c as f32 * 0.37) as u32) * SIGNS.len() as f32) as usize % SIGNS.len()] as char;
                let fade = 1.0 - back as f32 / trail as f32;
                holo::text(p, pos2(self.r.left() + (c as f32 + 0.5) * wide, self.r.top() + (row as f32 + 0.5) * high), Align2::CENTER_CENTER, Face::Mono, &sign.to_string(), 10.5 * self.k, if back == 0 { self.hot } else { a(self.tone, 0.85 * fade * fade) });
            }
        }
    }

    /// The minute that runs: it is turned with every new one.
    fn hourglass(&self, p: &Painter) {
        let now = Utc::now();
        let gone = (now.second() as f32 + now.nanosecond() as f32 / 1e9) / 60.0;
        let (m, high, wide) = (self.r.center(), self.r.height() * 0.44, self.r.height() * 0.30);
        // (How wide the glass is so far above or below its waist.)
        let glass = |up: f32| wide * (0.045 + 0.955 * (up.abs().powf(0.75) * PI / 2.0).sin()).min(1.0);
        let side = |way: f32| (0..=40).map(|s| { let up = 1.0 - 2.0 * s as f32 / 40.0; m + vec2(way * glass(up), -up * high) }).collect::<Vec<_>>();
        let mut light = Light::new(p);
        let sand = |light: &mut Light, from: f32, to: f32, dip: f32| {
            let at = |s: i32, way: f32| { let up = from + (to - from) * s as f32 / 16.0; m + vec2(way * glass(up) * 0.93, -up * high + if s == 0 { dip } else { 0.0 }) };
            let (left, right): (Vec<Pos2>, Vec<Pos2>) = (0..=16).map(|s| (at(s, -1.0), at(s, 1.0))).unzip();
            light.sheet(&left, &right, &[lit(self.deep, 0.10)], &[lit(self.tone, 0.16)]);
            // (Its grains sink with it.)
            for n in 0..150u32 {
                let up = from + (to - from) * chance(n + 300);
                light.spark(m + vec2((2.0 * chance(n + 700) - 1.0) * glass(up) * 0.88, -up * high), (0.7 + 0.8 * chance(n + 900)) * self.k, lit(mix(self.tone, self.hot, chance(n + 1100)), 0.8));
            }
        };
        let left = 0.86 * (1.0 - gone).powf(0.7);
        if left > 0.03 {
            sand(&mut light, left, 0.02, 0.0);
            light.strip(&[m + vec2(-glass(left) * 0.93, -left * high), m + vec2(glass(left) * 0.93, -left * high)], false, self.hair(p), a(self.hot, 0.9));
        }
        let heap = -0.96 + 0.80 * gone.powf(0.8) * 0.8;
        if gone > 0.01 {
            sand(&mut light, heap, -0.97, 0.0);
            let top = m + vec2(0.0, -heap * high - 7.0 * self.k * (gone * 6.0).min(1.0));
            light.sheet(&[m + vec2(-glass(heap) * 0.93, -heap * high), top], &[m + vec2(glass(heap) * 0.93, -heap * high), top], &[lit(self.tone, 0.16)], &[lit(self.tone, 0.16)]);
        }
        if gone < 0.99 {
            light.neon(&[m, m + vec2(0.0, -heap * high)], false, self.hair(p) * 1.2, a(self.hot, 0.9), 0.6);
            for n in 0..10u32 {
                let fall = (self.now * 1.4 + n as f32 / 10.0).rem_euclid(1.0);
                light.spark(m + vec2((chance(n) - 0.5) * 3.0 * self.k, -heap * high * fall * fall), 1.4 * self.k, lit(self.hot, 0.9));
            }
        }
        for way in [-1.0, 1.0] {
            light.strip(&side(way), false, self.hair(p) * 1.2, a(self.ink, 0.80));
            light.seg(m + vec2(-wide * 1.12, way * high), m + vec2(wide * 1.12, way * high), 2.2 * self.k, a(self.ink, 0.85));
        }
        light.paint(p);
    }

    fn waves(&self, p: &Painter) {
        let mut light = Light::new(p);
        for n in 0..7u32 {
            let back = n as f32 / 6.0;
            let line: Vec<Pos2> = (0..=64).map(|s| {
                let x = s as f32 / 64.0;
                let rises = (x * (5.0 + 1.3 * n as f32) + self.now * (0.5 + 0.16 * n as f32) + n as f32).sin() * 0.55 + (x * (11.0 - n as f32) - self.now * 0.7 + n as f32 * 2.0).sin() * 0.3;
                // (At its ends every line comes to rest.)
                self.at(x, 0.5 + rises * 0.36 * (x * PI).sin().max(0.0).powf(0.6) * (1.0 - 0.35 * back))
            }).collect();
            let colour = mix(self.hot, self.deep, back);
            light.neon(&line, false, self.hair(p) * (1.5 - 0.8 * back), a(colour, 0.95 - 0.6 * back), 0.7 * (1.0 - back));
        }
        light.paint(p);
    }

    fn galaxy(&self, p: &Painter) {
        let mut light = Light::new(p);
        let (middle, wide) = (self.r.center(), self.r.width() * 0.49);
        let (lean, turned) = (0.42f32, 0.32f32);
        for n in 0..620u32 {
            let out = 0.04 + 0.96 * chance(n).powf(0.75);
            let loose = (chance(n + 1000) + chance(n + 2000) - 1.0) * (0.5 - 0.22 * out);
            // (Two arms wound up; what is nearer the middle runs faster.)
            let angle = (n % 2) as f32 * PI + 4.6 * out.powf(0.6) + loose * 1.5 - self.now * 0.05 / (0.25 + out);
            let (x, y) = (angle.cos() * out, angle.sin() * out * lean + (chance(n + 3000) - 0.5) * 0.05);
            let at = middle + vec2(x * turned.cos() - y * turned.sin(), x * turned.sin() + y * turned.cos()) * wide;
            let blinks = 0.75 + 0.25 * (self.now * (0.6 + 1.5 * chance(n + 4000)) + n as f32).sin();
            let colour = if out < 0.22 { self.hot } else if n % 9 == 0 { self.ink } else { mix(self.tone, self.deep, out) };
            light.spark(at, (0.9 + 1.5 * chance(n + 5000).powi(3)) * self.k, lit(colour, blinks * (1.0 - 0.55 * out)));
        }
        light.spark(middle, 26.0 * self.k, lit(self.tone, 0.45));
        light.spark(middle, 9.0 * self.k, lit(self.hot, 0.9));
        light.paint(p);
    }

    fn fireworks(&self, p: &Painter) {
        let mut light = Light::new(p);
        for n in 0..4u32 {
            let beat = self.now / 3.4 + n as f32 * 0.25;
            let (age, turn) = (beat.rem_euclid(1.0) * 3.4, beat.floor() as u32);
            let one = |k: u32| chance(n * 101 + turn * 37 + k);
            let top = self.at(0.16 + 0.68 * one(1), 0.20 + 0.26 * one(2));
            let colour = [self.tone, self.deep, self.ink, self.tone][(one(3) * 4.0) as usize % 4];
            if age < 0.8 {
                // It goes up.
                let (from, s) = (self.at(0.16 + 0.68 * one(1) + 0.05 * (one(4) - 0.5), 1.0), age / 0.8);
                let at = |s: f32| from + (top - from) * (1.0 - (1.0 - s).powi(2));
                light.ribbon(&[at((s - 0.14).max(0.0)), at(s)], &[Color32::TRANSPARENT, a(self.hot, 0.9)], false, 1.5 * self.k);
                continue;
            }
            let t = age - 0.8;
            let fade = (1.0 - t / 2.4).clamp(0.0, 1.0);
            if t < 0.22 {
                light.spark(top, 30.0 * self.k * (1.0 - t / 0.22), lit(self.hot, 0.9));
            }
            for s in 0..46u32 {
                let angle = s as f32 / 46.0 * TAU + one(5) * 6.0;
                let far = (0.55 + 0.45 * chance(s * 3 + turn)) * 44.0 * self.k;
                // (Fast at first, then the air holds it and it falls.)
                let place = |t: f32| top + vec2(angle.cos(), angle.sin()) * far * (1.0 - (-2.6 * t).exp()) + vec2(0.0, 13.0 * self.k * t * t);
                light.ribbon(&[place((t - 0.16).max(0.0)), place(t)], &[Color32::TRANSPARENT, a(colour, fade)], false, 1.1 * self.k);
                if fade < 0.6 && chance(s + (self.now * 11.0) as u32) > 0.72 {
                    light.spark(place(t), 2.0 * self.k, lit(self.ink, fade * 1.4));
                }
            }
        }
        light.paint(p);
    }

    fn dna(&self, p: &Painter) {
        let mut light = Light::new(p);
        let turn = |x: f32| x * TAU * 1.6 + self.now * 0.7;
        let strand = |x: f32, half: f32| (self.at(0.03 + 0.94 * x, 0.5 + 0.38 * (turn(x) + half).sin()), 0.5 + 0.5 * (turn(x) + half).cos());
        for n in 0..=22 {
            let x = n as f32 / 22.0;
            let ((one, near), (two, _)) = (strand(x, 0.0), strand(x, PI));
            light.ribbon(&[one, two], &[a(mix(self.deep, self.tone, near), 0.25 + 0.55 * near), a(mix(self.tone, self.deep, near), 0.80 - 0.55 * near)], false, 1.3 * self.k);
        }
        for half in [0.0, PI] {
            let (way, light_): (Vec<Pos2>, Vec<Color32>) = (0..=70).map(|s| strand(s as f32 / 70.0, half)).map(|(at, near)| (at, a(mix(self.deep, self.hot, near), 0.30 + 0.70 * near))).unzip();
            light.ribbon(&way, &light_, false, 2.2 * self.k);
            for s in 0..=22 {
                let (at, near) = strand(s as f32 / 22.0, half);
                light.spark(at, (2.6 + 3.2 * near) * self.k, lit(mix(self.tone, self.hot, near), 0.35 + 0.6 * near));
            }
        }
        light.paint(p);
    }
}

/// Where there is land: a row for every three degrees from north to south, a bit for every three from west to east.
const LAND: [u128; 60] = [
        0x0, 0x0, 0xf807e00000000000000000, 0x7fbfff80000000000000000, 0x1c7fff80000000007800000,
        0x1802807ff800000201fff61000, 0x3c007c9f81ff0000c003fffffffc0, 0x87ffffff9e3f80007f8fffffffffff, 0x7ffffff1c1e0600ef7fffffffffff, 0x7fffff8300c0003dfffffffffff7c,
        0x183fff83e000002cfffffffffe040, 0xffff3f0000211fffffffffc0c0, 0x7fffff800053fffffffffff080, 0x3ffffc40000fffffffffffe000, 0x1ffffc00001fffffffffffc000,
        0x1ffff800005d7877ffffff9000, 0x1ffff00000701ff3fffffe0000, 0x1fffe000007017fbfffff22000, 0xfffc000003f00fffffff00000, 0x7ff8000007f99fffffff80000,
        0x3f0800000fffff7fffff80000, 0xf0000001fffff8fffff00000, 0x60000003ffff7f1fffc00000, 0x72000001ffffbe0f9e000000, 0x1e000003ffffbc0e0f080000,
        0x3000003fffff00607000000, 0x1c0001fffff80601000000, 0x3f8000fffff80000040000, 0x3fe00003fff00004200000, 0x3ff00001ffe00006600000,
        0x7ff80001ffc00002600000, 0x7fff0000ff800002007000, 0x7fff0000ff800000003800, 0x3fff0000ff800000000000, 0x1ffe0000ffc00000019000,
        0xffe0000ff98000007d800, 0x7fe0000ff1000000ff800, 0x7fc00007f3000003ffc00, 0xff000007e0000003ffe00, 0xff000007e0000003ffe00,
        0xfe000003c0000003ffe00, 0xfc0000000000000103c00, 0xf80000000000000001c00, 0xe00000000000000000000, 0xc00000000000000000000,
        0x1c00000000000000000000, 0x1800000000000000000000, 0x800000000000000000000, 0x0, 0x0,
        0x0, 0x0, 0x3000000000f01fffffc00, 0x1f00003ffffffffffffff0, 0x207f7f0007fffffffffffffff0,
        0x7fffffffc03fffffffffffffffe0, 0xffffffffffffffffffffffffffffff, 0xffffffffffffffffffffffffffffff, 0xffffffffffffffffffffffffffffff, 0xffffffffffffffffffffffffffffff,
];

impl Brush {
    /// The earth turning, its land in dots: bright where the sun stands now, dim where it is night.
    fn globe(&self, p: &Painter) {
        let (middle, high) = (self.r.center(), self.r.height() * 0.45);
        let day = f64::from(Utc::now().ordinal()) as f32;
        let sun_high = -23.44_f32.to_radians() * ((day + 10.0) / 365.25 * TAU).cos();
        let sun_long = PI - Utc::now().num_seconds_from_midnight() as f32 / 86_400.0 * TAU;
        // (Its axis leans towards Sir a little; one turn takes 40 seconds.)
        let (turned, (lean, upright)) = (self.now * TAU / 40.0, 0.36_f32.sin_cos());
        let mut light = Light::new(p);
        for (n, row) in LAND.iter().enumerate() {
            let lat = (88.5 - 3.0 * n as f32).to_radians();
            let dots = (120.0 * lat.cos()).round() as u32;
            for dot in 0..dots {
                let long = (dot as f32 + 0.5) / dots as f32;
                if row >> (119 - (long * 120.0) as u32) & 1 == 0 {
                    continue;
                }
                let long = long * TAU - PI;
                let (x, y, z) = (lat.cos() * (long + turned).sin(), lat.sin(), lat.cos() * (long + turned).cos());
                let (y, z) = (y * upright - z * lean, y * lean + z * upright);
                let sun = lat.sin() * sun_high.sin() + lat.cos() * sun_high.cos() * (long - sun_long).cos();
                let lit_up = ((sun + 0.12) / 0.3).clamp(0.0, 1.0);
                let at = middle + vec2(x, -y) * high;
                let colour = if z < 0.0 { a(self.deep, 0.10) } else { lit(mix(self.deep, self.hot, lit_up), (0.22 + 0.78 * lit_up) * (0.35 + 0.65 * z)) };
                light.grain(at, if z < 0.0 { 0.8 } else { 1.0 + 0.5 * z } * self.k, colour);
            }
        }
        let rim: Vec<Pos2> = (0..96).map(|s| middle + vec2((s as f32 / 96.0 * TAU).cos(), (s as f32 / 96.0 * TAU).sin()) * high * 1.02).collect();
        light.neon(&rim, true, self.hair(p), self.tone, 0.55);
        light.paint(p);
    }

    /// A lava lamp: warm drops that rise, cool down at the top and sink again.
    fn lava(&self, p: &Painter) {
        let half = |y: f32| 0.085 + 0.055 * (PI * (y - 0.12) / 0.76).sin().max(0.0);
        let mut light = Light::new(p);
        let long = self.r.width();
        let place = |x: f32, y: f32| pos2(self.r.center().x + x * long, self.r.top() + y * self.r.height());
        for n in 0..9u32 {
            let speed = 0.11 + 0.10 * chance(n + 7);
            let way = (self.now * speed + chance(n) * TAU).cos();
            let y = 0.5 - 0.31 * way * way.abs().powf(0.35).max(0.2);
            let big = (8.0 + 9.0 * chance(n + 20)) * self.k;
            let x = (half(y) - big / long).max(0.0) * (self.now * 0.23 + n as f32 * 2.1).sin() * 0.8;
            let warm = ((y - 0.15) / 0.7).clamp(0.0, 1.0);
            light.spark(place(x, y), big * 1.7, lit(mix(self.deep, self.tone, warm), 0.75));
            light.spark(place(x, y), big * 0.85, lit(mix(self.tone, self.hot, warm), 0.9));
        }
        // (What lies at the bottom, where the lamp warms it.)
        light.spark(place(0.0, 0.84), 17.0 * self.k, lit(self.tone, 0.8));
        light.spark(place(0.0, 0.85), 8.0 * self.k, lit(self.hot, 0.9));
        for side in [-1.0, 1.0] {
            let glass: Vec<Pos2> = (0..=30).map(|s| 0.12 + 0.76 * s as f32 / 30.0).map(|y| place(side * half(y), y)).collect();
            light.strip(&glass, false, self.hair(p), a(self.ink, 0.45));
        }
        for (y, to, wide, narrow) in [(0.12, 0.04, half(0.12), 0.05), (0.88, 0.97, half(0.88), 0.12)] {
            light.strip(&[place(-wide, y), place(-narrow, to), place(narrow, to), place(wide, y)], true, self.hair(p), a(self.ink, 0.6));
        }
        light.paint(p);
    }
}

/// How strong the music is now from low to high, 0 to 1.
pub fn spectrum(count: usize) -> Vec<f32> {
    let bands = crate::pc_audio::bands();
    (0..count).map(|n| { let at = n as f32 / (count - 1).max(1) as f32 * (bands.len() - 1) as f32; let low = at as usize; let high = (low + 1).min(bands.len() - 1); bands[low] + (bands[high] - bands[low]) * at.fract() }).collect()
}

/// Every name `paint` knows (`widget_data::SOURCES` names them).
pub const ALL: [&str; 14] = ["solar", "aquarium", "fire", "rainfall", "snowfall", "stars", "matrix", "hourglass", "waves", "galaxy", "fireworks", "dna", "globe", "lava"];
