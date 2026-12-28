//! "Rook B1": a board on which the song's own moves are played as they are sung. The story runs by
//! the squares the song names, so it keeps up with whichever timing of its words was found.
use super::*;
use crate::chess_engine::{square_of, Kind};
use std::sync::LazyLock;

/// The squares it names, and when by the usual timing of its words (s): `STORY` goes by that.
const NAMED: [(&str, f32); 15] = [
    ("b5", 21.8), ("h5", 30.6), ("f7", 35.4), ("g4", 40.3), ("g3", 42.4), ("f5", 43.4), ("b1", 47.9), ("b1", 49.0),
    ("e2", 70.6), ("d3", 74.6), ("g3", 88.3), ("e2", 92.2), ("d3", 96.1), ("b1", 101.1), ("b1", 102.1),
];

/// What happens (s): `=` a position, `go` moves with the time between them, `bar` who stands better
/// (-1 to 1), `view` where the eye goes (file, rank, how near, turned by how many degrees); else
/// something that shows from the first time to the second.
const STORY: &str = "
0.2 = rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR
0 bar 0
0 view 4 4 .8 -40
0.1 view 4 4 1 0
5.95 go .7 d2d4 d7d5
9.2 view 3.4 3.6 1.2 -8
10.4 go 0 c2c4
10.8 12 arrow idea c4 d5
11.9 = 5k2/p7/1p2pP2/3p2K1/P7/4P3/6P1/8
12 view 5.4 5.6 1.3 7
12.35 13.6 arrow good g5 g6
12.9 go .5 g5g6 f8g8
13.85 15.6 arrow good f6 f7
14 go .55 f6f7 g8f8 g6f6
14.4 bar .85
16.3 18.7 shut e8 g8 e7 g7
16.3 18.7 shiver f8
16.9 go .85 d5d4 e3d4
18.75 go .6 e6e5 d4e5
19 bar .95
19.95 go 0 a7a6
20 view 2.2 4.9 1.45 -6
20.3 22 arrow bad b6 b5
20.5 22 arrow good a4 b5
22 view 5.6 5.6 1.35 5
22.4 go .5 f6f5 a6a5
24.1 go .34 e5e6 f8g7 g2g4 g7h8 f5g6 b6b5 f7f8q
26.5 27.8 sign # h8
26.4 bar 1
27.9 = 5k2/p7/1p2pP2/3p2K1/P7/4P3/6P1/8
28 bar .85
28 view 6 4.9 1.45 -6
29.6 go 0 g5h5
30.3 34.7 sign ?? h5
30.4 bar -.7
31 view 4.3 4 1.15 4
31.4 33.4 arrow bad d5 d1
32.4 34.6 ghost q d1
33.4 34.7 shake
34.9 view 5 4.4 1.2 0
35 go 0 f8f7
36.2 38.9 arrow bad d5 d1
37.3 39 ghost q d1
39.6 go 1 h5g4 f7f6 g4g3
43 go 0 f6f5
43.9 bar -1
43.9 45.8 glow d5 e6
45.1 46.6 shake
46.3 = r1bq1rk1/pp1nbppp/2p1pn2/3p4/2PP4/2NBP1N1/PP3PPP/R1BQK2R
46.4 view 1.7 1.6 1.75 -9
46.4 bar .1
47.5 go 0 a1b1
48.5 49.05 stomp b1
49.4 55 sign ?? b1
49.6 bar -.35
51 view 4 4.6 1.05 6
51.1 53.4 laugh
53.1 view 1.8 1.7 1.6 -12
55 view 5.8 1.6 1.6 8
55.2 59 arrow good e1 g1
55.7 59 arrow good h1 f1
56 59 ghost K g1
56 59 ghost R f1
57.1 view 2 2 1.45 -10
59 62.8 arrow bad b1 b2
59 62.8 sign ? b1
62.7 view 4 4 1 0
62.9 66 spin
66.2 67 shake
66.4 = rnbqkb1r/ppp1pppp/5n2/3p4/3P4/4P3/PPP2PPP/RNBQKBNR
66.5 bar .1
67 view 5 2 1.55 -7
69.9 go 0 g1e2
70.6 72.6 sign ?! e2
70.9 74.8 glow f1
71.2 72.8 arrow bad f1 e2
72.9 view 4.2 2.2 1.6 6
73 74.8 arrow good f1 d3
73.6 74.8 ghost B d3
74.3 go .7 e7e6 e2g3
75.4 view 6.2 2.6 1.6 -8
76.2 88 glow g3
76.3 78.6 sign ? g3
78 go 0 f8e7
78.7 view 3.6 3.6 1.25 5
79.4 go 0 c2c4
80.7 view 5.6 3 1.45 -6
81.4 go 0 e8g8
82.7 84.4 sign ? g3
84.4 view 4.2 4 1.2 4
84.5 86.6 glow d4 e4 d5 e5
84.9 86.6 ghost N f3
85.1 86.6 arrow good f3 e5
85.1 86.6 arrow good f3 d4
86.4 view 6 2.6 1.6 -7
86.5 88.2 sign ? g3
88.5 = rnbqkb1r/ppp1pppp/5n2/3p4/3P4/4P3/PPP2PPP/RNBQKBNR
88.6 view 5 2 1.6 7
91.5 go 0 g1e2
92.2 94.3 sign ?! e2
92.6 96.2 glow f1
93 94.4 arrow bad f1 e2
94.6 96.2 arrow good f1 d3
95 96.2 ghost B d3
96.3 view 4 4 1 0
96.5 go .37 e7e6 e2g3 f8e7 c2c4 e8g8 b1c3 c7c6 f1d3 b8d7
99.9 view 1.7 1.6 1.75 9
100.7 go 0 a1b1
101.6 102.15 stomp b1
102.5 108 sign ?? b1
102.6 bar -.35
104.2 view 4 4.6 1.05 -6
104.3 106.6 laugh
106.3 view 1.8 1.7 1.6 12
108 view 5.8 1.6 1.6 -8
108.3 112 arrow good e1 g1
108.8 112 arrow good h1 f1
109 112 ghost K g1
109 112 ghost R f1
110.2 view 2 2 1.45 10
112.1 116.1 arrow bad b1 b2
112.1 116.1 sign ? b1
114.2 view 4 3.6 1.05 0
116.2 119 laugh
118.3 view 3.4 2 1.4 -5
119.4 400 fall e1
119.6 bar -1
";

const LIGHT: u32 = 0xEBECD0;
const DARK: u32 = 0x739552;
const GOOD: u32 = 0x9BD84A;
const BAD: u32 = 0xFA412D;
const IDEA: u32 = 0xFFB52E;
/// How long a move takes (s).
const MOVES: f32 = 0.34;

/// Where a man comes to stand (`there`) or is taken off, when, and how long that takes.
struct Key {
    at: f32,
    takes: f32,
    to: Vec2,
    there: bool,
}

struct Man {
    kind: Kind,
    white: bool,
    keys: Vec<Key>,
}

struct Mark {
    from: f32,
    to: f32,
    what: &'static str,
    on: Vec<&'static str>,
}

/// Something with a value from a time on, eased from the one before it.
type Turns<const N: usize> = Vec<(f32, [f32; N])>;

#[derive(Default)]
struct Story {
    men: Vec<Man>,
    marks: Vec<Mark>,
    bar: Turns<1>,
    view: Turns<4>,
    /// The last squares a man left and came to.
    went: Vec<(f32, [Vec2; 2])>,
}

/// The middle of a square, files to the right and ranks away from us.
fn square(name: &str) -> Vec2 {
    let at = square_of(name).unwrap_or(0);
    v(f32::from(at % 8) + 0.5, f32::from(at / 8) + 0.5)
}

/// Whether a square is a light one, if `word` names one.
pub(super) fn light(word: &str) -> Option<bool> {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    let at = square_of(&word.to_ascii_lowercase()).filter(|_| word.len() == 2)?;
    Some((at % 8 + at / 8) % 2 == 1)
}

fn kind(letter: &str) -> Kind {
    match letter.to_ascii_lowercase().as_str() {
        "p" => Kind::Pawn,
        "n" => Kind::Knight,
        "b" => Kind::Bishop,
        "r" => Kind::Rook,
        "q" => Kind::Queen,
        _ => Kind::King,
    }
}

static TOLD: LazyLock<Story> = LazyLock::new(|| {
    let mut story = Story::default();
    for line in STORY.lines().filter(|l| !l.is_empty()) {
        let words: Vec<&'static str> = line.split(' ').collect();
        let number = |i: usize| words[i].parse::<f32>().expect("a number");
        match words[1] {
            "=" => story.set(number(0), words[2]),
            "go" => (3..words.len()).for_each(|i| story.go(number(0) + number(2) * (i - 3) as f32, words[i])),
            "bar" => story.bar.push((number(0), [number(2)])),
            "view" => story.view.push((number(0), [number(2), number(3), number(4), number(5)])),
            _ => story.marks.push(Mark { from: number(0), to: number(1), what: words[2], on: words[3..].to_vec() }),
        }
    }
    story
});

impl Story {
    /// Everybody goes to his place in `fen`; who has none leaves, who is missing comes (back).
    fn set(&mut self, at: f32, fen: &str) {
        let mut free: Vec<usize> = (0..self.men.len()).collect();
        for (row, rank) in fen.split('/').enumerate() {
            let mut file = 0;
            for c in rank.chars() {
                if let Some(n) = c.to_digit(10) {
                    file += n;
                    continue;
                }
                let (to, white, kind) = (v(file as f32 + 0.5, 7.5 - row as f32), c.is_uppercase(), kind(&c.to_string()));
                file += 1;
                let far = |i: &usize| { let last = &self.men[*i].keys[self.men[*i].keys.len() - 1]; (last.to - to).length() + if last.there { 0. } else { 20. } };
                let one = free.iter().copied().filter(|i| self.men[*i].kind == kind && self.men[*i].white == white).min_by(|a, b| far(a).total_cmp(&far(b)));
                let i = one.unwrap_or_else(|| {
                    self.men.push(Man { kind, white, keys: Vec::new() });
                    self.men.len() - 1
                });
                free.retain(|k| *k != i);
                let stood = self.men[i].keys.last().is_some_and(|k| k.there);
                // (At the very first they come down one after the other.)
                let wait = if at < 1. { 0.5 * to.x + 0.11 * (3.5 - (to.y - 4.).abs()) } else { 0. };
                self.men[i].keys.push(Key { at: at + wait, takes: if stood { 0.7 } else { 0.45 }, to, there: true });
            }
        }
        // (No last move to mark in a new position.)
        self.went.push((at, [v(-9., -9.); 2]));
        for i in free {
            let to = self.men[i].keys[self.men[i].keys.len() - 1].to;
            self.men[i].keys.push(Key { at, takes: 0.3, to, there: false });
        }
    }

    fn on(&mut self, place: Vec2) -> Option<&mut Man> {
        self.men.iter_mut().find(|m| m.keys.last().is_some_and(|k| k.there && k.to == place))
    }

    fn go(&mut self, at: f32, step: &'static str) {
        let (from, to) = (square(&step[..2]), square(&step[2..4]));
        if let Some(taken) = self.on(to) {
            taken.keys.push(Key { at: at + 0.8 * MOVES, takes: 0.1, to, there: false });
            self.marks.push(Mark { from: at + 0.8 * MOVES, to: at + 1.6, what: "burst", on: vec![&step[2..4]] });
        }
        let Some(man) = self.on(from) else { return };
        man.keys.push(Key { at, takes: MOVES, to, there: true });
        let (white, castles) = (man.white, man.kind == Kind::King && (to.x - from.x).abs() > 1.5);
        self.went.push((at, [from, to]));
        if castles {
            let side = if to.x > from.x { (7.5, 5.5) } else { (0.5, 3.5) };
            if let Some(rook) = self.on(v(side.0, to.y)) {
                rook.keys.push(Key { at: at + 0.1, takes: MOVES, to: v(side.1, to.y), there: true });
            }
        }
        if step.len() > 4 {
            let there = at + MOVES;
            self.on(to).expect("the pawn").keys.push(Key { at: there, takes: 0.1, to, there: false });
            self.men.push(Man { kind: kind(&step[4..]), white, keys: vec![Key { at: there, takes: 0.25, to, there: true }] });
            self.marks.push(Mark { from: there, to: there + 1.6, what: "burst", on: vec![&step[2..4]] });
        }
    }
}

/// Eased from one value to the next.
fn turned<const N: usize>(turns: &Turns<N>, t: f32, takes: f32) -> [f32; N] {
    let mut now = turns[0].1;
    for (at, to) in turns.iter().take_while(|k| k.0 <= t) {
        let x = smooth((t - at) / takes);
        now = std::array::from_fn(|i| mix(now[i], to[i], x));
    }
    now
}

/// Where the story is at `t` of the song: between the squares it named and those it will.
pub(super) fn clock(score: &Score, t: f32) -> f32 {
    let (mut from, mut off, mut before) = (0, 0., None::<(f32, f32)>);
    for (square, told) in NAMED {
        let named = |w: &crate::party_styles::Word| w.text.trim_matches(|c: char| !c.is_alphanumeric()).eq_ignore_ascii_case(square);
        // (One that was left out must not send it to where the same square comes again.)
        let Some(i) = score.words[from..].iter().position(named).map(|i| from + i).filter(|i| (score.words[*i].from - told - off).abs() < if before.is_some() { 5. } else { 12. }) else { continue };
        let at = score.words[i].from;
        if at > t {
            return before.map_or(t - (at - told), |(was, then)| then + (told - then) * (t - was) / (at - was).max(0.01));
        }
        (from, off, before) = (i + 1, at - told, Some((at, told)));
    }
    t - off
}

/// The eye that looks at the board.
struct Eye {
    to: Vec2,
    turn: Rot2,
    mid: Vec2,
    scale: f32,
}

impl Eye {
    /// Sine and cosine of how steeply it looks down, and how far off it is (squares).
    const DOWN: (f32, f32) = (0.8, 0.6);
    const FAR: f32 = 12.;

    /// Where a point of the board is seen, `high` above it, and how large a square is there.
    fn on(&self, p: Vec2, high: f32) -> (Vec2, f32) {
        let q = self.turn * (p - self.to);
        let s = self.scale / (1. + (q.y * Self::DOWN.1 - high * Self::DOWN.0) / Self::FAR).max(0.2);
        (self.mid + v(q.x, -(q.y * Self::DOWN.0 + high * Self::DOWN.1)) * s, s)
    }

    fn quad(&self, mid: Vec2, r: Vec2) -> [Vec2; 4] {
        [v(-r.x, -r.y), v(r.x, -r.y), v(r.x, r.y), v(-r.x, r.y)].map(|c| self.on(mid + c, 0.).0)
    }
}

/// The lines of a drawing (as much of SVG as `chess_look` uses), its curves drawn out.
fn lines(svg: &str) -> Vec<Vec<Vec2>> {
    let mut all: Vec<Vec<Vec2>> = Vec::new();
    let marks: Vec<usize> = svg.char_indices().filter(|(_, c)| c.is_ascii_alphabetic()).map(|(i, _)| i).collect();
    for (k, i) in marks.iter().enumerate() {
        let end = marks.get(k + 1).copied().unwrap_or(svg.len());
        let n: Vec<f32> = svg[i + 1..end].split_whitespace().filter_map(|n| n.parse().ok()).collect();
        if &svg[*i..=*i] == "M" {
            all.push(vec![v(n[0], n[1])]);
            continue;
        }
        let Some(line) = all.last_mut() else { continue };
        let from = line[line.len() - 1];
        match &svg[*i..=*i] {
            "H" => line.push(v(n[0], from.y)),
            "V" => line.push(v(from.x, n[0])),
            "L" => line.push(v(n[0], n[1])),
            "C" => {
                let (b, c, d) = (v(n[0], n[1]), v(n[2], n[3]), v(n[4], n[5]));
                line.extend((1..=9).map(|k| { let (t, s) = (k as f32 / 9., 1. - k as f32 / 9.); from * s * s * s + b * 3. * s * s * t + c * 3. * s * t * t + d * t * t * t }));
            }
            // (The balls of the queen's crown: the long way round, clockwise.)
            "A" => {
                let (r, to) = (n[0], v(n[5], n[6]));
                let way = to - from;
                let c = from + 0.5 * way + way.rot90().normalized() * (r * r - 0.25 * way.length_sq()).max(0.).sqrt();
                let (a, b) = ((from - c).angle(), (to - c).angle());
                line.extend((1..=16).map(|k| c + Vec2::angled(a + (b - a).rem_euclid(TAU) * k as f32 / 16.) * r));
            }
            _ => {}
        }
    }
    all
}

/// The men's outlines, from the drawings of his own chess board, as `type_::drawn` reads them.
static OUTLINES: LazyLock<[String; 6]> = LazyLock::new(|| std::array::from_fn(|k| {
    let slab = if k == Kind::Pawn as usize { "" } else { crate::chess_look::SLAB };
    let all = lines(&format!("{}{slab}", crate::chess_look::SHAPES[k][0]));
    all.iter().map(|line| line.iter().enumerate().map(|(i, p)| format!("{} {} {} ", if i == 0 { "M" } else { "L" }, p.x, p.y)).collect::<String>()).collect()
}));
/// The lines on them.
static CREASES: LazyLock<[Vec<Vec<Vec2>>; 6]> = LazyLock::new(|| std::array::from_fn(|k| lines(crate::chess_look::SHAPES[k][2])));

/// A man as he stands now.
struct Stands {
    kind: Kind,
    white: bool,
    at: Vec2,
    lift: f32,
    turn: f32,
    seen: f32,
    /// The colour of what is only thought of.
    ghost: Option<u32>,
}

impl Man {
    /// Where he is at `t`, how high above the board, and how much of him is there.
    fn now(&self, t: f32) -> (Vec2, f32, f32) {
        let (mut at, mut lift, mut there) = (self.keys[0].to, 0., 0.);
        for (i, key) in self.keys.iter().enumerate().take_while(|(_, k)| k.at <= t) {
            let x = ((t - key.at) / key.takes).clamp(0., 1.);
            if i == 0 || there < 0.01 && key.there {
                // (He comes down out of the dark.)
                (at, lift) = (key.to, 2.6 * (1. - x).powi(2));
            } else {
                let way = key.to - at;
                lift = (PI * x).sin() * (0.1 * way.length()).min(0.45);
                at += way * smooth(x);
            }
            there = mix(there, f32::from(u8::from(key.there)), smooth(x));
        }
        (at, lift, there)
    }
}

impl Art<'_> {
    /// "Rook B1".
    pub(super) fn chess(&mut self, h: Vec2) {
        let (t, free, story) = (self.t, self.cues.free, &*TOLD);
        let all = |what: &'static str| story.marks.iter().filter(move |m| m.what == what);
        let on = |what: &'static str| all(what).filter(move |m| m.from <= t && t < m.to);
        // How far something that shows for a while has come in (and is not yet going).
        let shows = |m: &Mark| smooth((t - m.from) / 0.22) * smooth((m.to - t) / 0.22);
        // A dark hall, one lamp over the table.
        self.wash(Vec2::ZERO, h * 2., ink(0x090B06), ink(0x1C2414));
        self.halo(v(0., 0.3 * h.y), v(1.9, 1.1) * h.y, a(ink(0x9CC060), 0.42));
        for (wide, strong) in [(0.62, 0.1), (0.34, 0.12)] {
            self.ray(v(0., -1.25 * h.y), v(0., 1.9 * h.y), wide, a(ink(0xE9F2C8), strong));
        }
        let [file, rank, near, turn] = turned(&story.view, t, 1.3);
        let spin: f32 = on("spin").map(|m| 360. * smooth((t - m.from) / (m.to - m.from))).sum();
        let landed: f32 = all("stomp").filter(|m| t >= m.to).map(|m| (-9. * (t - m.to)).exp()).sum();
        let shake = 0.012 * h.y * (on("shake").map(|m| (m.to - t) / (m.to - m.from)).sum::<f32>() + 1.4 * landed);
        let eye = Eye {
            to: v(file, rank),
            turn: Rot2::from_angle((turn + spin + 2.2 * (0.23 * t).sin()).to_radians()),
            mid: v(shake * (61. * t).sin(), if h.x > 0.9 * h.y { 0.14 } else { 0.24 } * h.y + shake * (47. * t).cos()),
            scale: near * (0.176 * h.y).min(0.168 * h.x),
        };
        let lamp = |p: Vec2, c: u32| blend(ink(c), BLACK, (0.045 * (p - eye.to).length()).min(0.5));
        let edge = |a: f32| [v(-a, -a), v(8. + a, -a), v(8. + a, 8. + a), v(-a, 8. + a)];
        // The board: its frame, the dark squares as one, the light ones on it.
        let foot = eye.on(v(4., 4.), -0.4).0;
        self.halo(foot + v(0., 0.5 * eye.scale), v(8.6, 5.6) * eye.scale, a(BLACK, 0.75));
        for i in 0..4 {
            let [a, b] = [edge(0.6)[i], edge(0.6)[(i + 1) % 4]];
            self.shape([eye.on(a, 0.).0, eye.on(b, 0.).0, eye.on(b, -0.42).0, eye.on(a, -0.42).0], lamp((a + b) * 0.5, 0x2E2418));
        }
        self.shape(edge(0.6).map(|p| eye.on(p, 0.).0), lamp(v(4., 0.), 0x4A3A26));
        self.shape(edge(0.06).map(|p| eye.on(p, 0.).0), ink(0x16110B));
        let (mid, u) = (self.mid, self.u);
        self.out.net(9, 9, &|x, y| { let p = v(8. * x, 8. * y); (mid + eye.on(p, 0.).0 * u, lamp(p, DARK)) });
        let whole = Vec2::splat(0.5);
        for i in (0..64).filter(|i| (i % 8 + i / 8) % 2 == 1) {
            let p = v((i % 8) as f32 + 0.5, (i / 8) as f32 + 0.5);
            self.shape(eye.quad(p, whole), lamp(p, LIGHT));
        }
        // The last move, the square that is named, and what is marked.
        if let Some((at, squares)) = story.went.iter().rev().find(|w| w.0 <= t).filter(|w| w.1[0].x > 0.) {
            for p in squares {
                self.shape(eye.quad(*p, whole), a(ink(0xFFF03C), 0.52 * smooth((t - at) / 0.15)));
            }
        }
        let named = NAMED.iter().rev().find(|n| n.1 - 0.1 <= t).filter(|n| t - n.1 < 1.7);
        if let Some((name, at)) = named {
            let (p, x) = (square(name), (t - at + 0.1) / 1.8);
            self.halo(eye.on(p, 0.).0, v(1.5, 1.2) * eye.scale, a(ink(0xFFF6A0), 0.7 * (1. - x)));
            for late in [0., 0.22] {
                let x = ((x - late) / (1. - late)).clamp(0., 1.);
                let ring = eye.quad(p, Vec2::splat(0.5 + 1.3 * x)).map(|c| self.at(c));
                self.out.stroke(&ring, true, 0.09 * eye.scale * u * (1. - 0.6 * x), a(ink(0xFFF6C0), if x > 0. { 1. - x } else { 0. }));
            }
        }
        for (what, c) in [("shut", BAD), ("glow", IDEA)] {
            for m in on(what) {
                let beat = 0.5 + 0.2 * (7. * t).sin();
                for p in m.on.iter().map(|s| square(s)) {
                    self.shape(eye.quad(p, whole), a(ink(c), beat * shows(m)));
                    if what == "shut" {
                        self.cross(&eye, p, 0.24, shows(m));
                    }
                }
            }
        }
        // Its letters and figures; those of the square that is named light up.
        for i in 0..8usize {
            for (name, p) in [(&"abcdefgh"[i..=i], v(i as f32 + 0.5, -0.33)), (&"12345678"[i..=i], v(-0.33, i as f32 + 0.5))] {
                let lit = named.is_some_and(|n| n.0.contains(name));
                let (at, s) = eye.on(p, 0.);
                self.label(Face::Heavy, name, at, s * if lit { 0.46 } else { 0.3 }, if lit { ink(0xFFF03C) } else { lamp(p, 0xD9CDA8) });
            }
        }
        // Who stands on it, from the far side to ours.
        let laugh: f32 = on("laugh").map(shows).sum();
        let mut men: Vec<Stands> = story.men.iter().filter_map(|m| {
            let (mut at, mut lift, seen) = m.now(t);
            let here = |k: &&Mark| (square(k.on[0]) - at).length() < 0.1;
            let turn = all("fall").filter(|k| k.from <= t && m.white).find(here).map_or(0., |k| 1.5 * (1. - (1. - ((t - k.from) / 0.9).min(1.)).powi(3)));
            lift += on("stomp").find(here).map_or(0., |k| 1.5 * (PI * (t - k.from) / (k.to - k.from)).sin());
            if !m.white {
                lift += 0.3 * laugh * (7. * t + 0.8 * at.x).sin().abs();
            }
            if on("shiver").any(|k| here(&k)) {
                at.x += 0.05 * (43. * t).sin();
            }
            (seen > 0.01).then_some(Stands { kind: m.kind, white: m.white, at, lift, turn, seen, ghost: None })
        }).collect();
        men.extend(on("ghost").map(|m| Stands { kind: kind(m.on[0]), white: m.on[0] != "q", at: square(m.on[1]), lift: 0.12 + 0.06 * (3. * t).sin(), turn: 0., seen: 0.62 * shows(m), ghost: Some(if m.on[0] == "q" { BAD } else { GOOD }) }));
        men.sort_by(|a, b| (eye.turn * b.at).y.total_cmp(&(eye.turn * a.at).y));
        for m in &men {
            self.man(&eye, m, lamp(m.at, 0xFFFFFF));
        }
        for m in on("arrow") {
            let c = ink(match m.on[0] { "good" => GOOD, "bad" => BAD, _ => IDEA });
            let [from, to] = [m.on[1], m.on[2]].map(square);
            self.arrow(&eye, from, from + (to - from) * smooth((t - m.from) / 0.3), a(c, 0.82 * shows(m)));
            if m.on[0] == "bad" && t - m.from > 0.35 && (to - from).length() < 1.5 {
                self.cross(&eye, to, 0.34, shows(m));
            }
        }
        for m in on("burst") {
            let (x, (at, s)) = ((t - m.from) / (m.to - m.from), eye.on(square(m.on[0]), 0.4));
            self.halo(at, Vec2::splat(1.2 * s), a(ink(0xFFF2B0), 0.8 * (1. - x).powi(3)));
            for i in 0..16 {
                let way = Vec2::angled(TAU * (i as f32 + 0.6 * rnd(i, 7)) / 16.) * v(1., 0.75);
                let far = (0.5 + 1.1 * rnd(i, 9)) * (1. - (1. - x).powi(3));
                self.dot(at + (way * far + v(0., 0.9 * x * x)) * s, 0.09 * s * (1. - x), blend(ink(LIGHT), ink(0xFFC83C), rnd(i, 11)));
            }
        }
        for m in on("sign") {
            let (at, s) = eye.on(square(m.on[1]), 0.95);
            let size = 0.36 * s * spring(t - m.from, 0.4, 0.5) * smooth((m.to - t) / 0.2);
            let c = ink(match m.on[0] { "?!" => 0xF0B429, "?" => 0xFF9A3C, _ => BAD });
            let at = at + v(0.42, -0.1) * s;
            self.halo(at, Vec2::splat(2.2 * size), a(c, 0.5));
            self.dot(at, 1.1 * size, WHITE);
            self.dot(at, size, c);
            self.label(Face::Heavy, m.on[0], at, 1.05 * size, WHITE);
        }
        // Who stands better, as beside every board: White from below.
        if h.x > 1.25 * h.y {
            let [better] = turned(&story.bar, t, 0.8);
            let (x, top, low) = (0.1 * h.y - h.x, -0.28 * h.y, 0.9 * h.y);
            let line = low - (low - top) * (0.5 + 0.46 * better);
            self.box_at(v(x, 0.5 * (top + low)), v(0.056 * h.y, low - top + 8.), 7., ink(0x0A0C07));
            self.box_at(v(x, 0.5 * (top + low)), v(0.044 * h.y, low - top), 4., ink(0x3A3A36));
            self.box_at(v(x, 0.5 * (line + low)), v(0.044 * h.y, low - line), 4., ink(0xF2F2EC));
            self.rect(v(x, 0.5 * (top + low)), v(0.056 * h.y, 2.), ink(BAD));
        }
        for i in 0..26 {
            // (Dust in the light.)
            let f = (0.03 * t * (0.6 + rnd(i, 3)) + rnd(i, 4)).fract();
            let p = v((rnd(i, 5) - 0.5) * 2.4 + 0.08 * (0.5 * t + i as f32).sin(), 1.1 - 2.1 * f) * h.y;
            self.dot(p, 1.2 + 1.6 * rnd(i, 6), a(ink(0xF4F6D8), 0.4 * (PI * f).sin()));
        }
        // The words stand in the dark over it.
        let dark = |alpha: f32| a(ink(0x090B06), alpha * (1. - 0.6 * free));
        self.wash(v(0., -0.77 * h.y), v(2. * h.x, 0.46 * h.y), dark(0.84), dark(0.66));
        self.wash(v(0., -0.44 * h.y), v(2. * h.x, 0.2 * h.y), dark(0.66), dark(0.));
    }

    /// Two bars across a square.
    fn cross(&mut self, eye: &Eye, p: Vec2, r: f32, strong: f32) {
        for way in [v(1., 1.), v(1., -1.)] {
            let ends = [p - way * r, p + way * r].map(|p| self.at(eye.on(p, 0.).0));
            self.out.stroke(&ends, false, 0.13 * eye.scale * self.u, a(ink(BAD), strong));
        }
    }

    fn arrow(&mut self, eye: &Eye, from: Vec2, to: Vec2, c: Color32) {
        let way = (to - from).normalized();
        let (side, neck) = (way.rot90(), to - way * 0.42);
        let put = |p: Vec2| eye.on(p, 0.02).0;
        if (to - from).length() > 0.45 {
            self.shape([put(from + side * 0.11), put(from - side * 0.11), put(neck - side * 0.11), put(neck + side * 0.11)], c);
        }
        self.shape([put(to + way * 0.08), put(neck + side * 0.3), put(neck - side * 0.3)], c);
    }

    fn man(&mut self, eye: &Eye, m: &Stands, lamp: Color32) {
        let (foot, s) = eye.on(m.at, 0.);
        let base = foot + v(0., 0.13 * s) - v(0., m.lift * s);
        let (k, size, turn) = (m.kind as usize, s / 92., Rot2::from_angle(m.turn));
        let lit = f32::from(lamp.r()) / 255.;
        let mark = self.out.mark();
        self.oval(foot + v(0.06, 0.15) * s, v(0.4, 0.15) * s * (1. - 0.2 * m.lift.min(2.)), a(BLACK, 0.42 / (1. + 1.6 * m.lift)));
        let [light, body, shade, line, crease] = match (m.ghost, m.white) {
            (Some(c), _) => [WHITE, blend(ink(c), WHITE, 0.4), ink(c), ink(c), ink(c)],
            (_, true) => [0xFFFFFF, 0xF6F3E6, 0xA9A48C, 0x23261A, 0x6E6A56].map(ink),
            _ => [0x8C8A80, 0x4C4B46, 0x1E1E1B, 0xC9D0B0, 0xA8AA98].map(ink),
        }.map(|c| blend(BLACK, c, 0.35 + 0.65 * lit));
        let (mid, u) = (self.mid, self.u);
        // (Hundredths of his square, his foot in the middle of it.)
        let place = move |p: Vec2| mid + (base + turn * ((p - v(50., 89.)) * size)) * u;
        let picture = super::super::super::type_::drawn(&OUTLINES[k]);
        let em = 100. * size * u;
        self.out.outline(&picture, em, line, (3.4 * size * u).max(1.), 1., &move |p| Some(place(p * 100.)));
        self.out.shade = Some(Box::new(move |p: Vec2| { let x = p.x; if x < 0.45 { blend(light, body, (x - 0.2) / 0.25) } else { blend(body, shade, (x - 0.45) / 0.32) } }));
        self.out.word(&picture, em, WHITE, Blur::None, &|_, _| Some(STILL), &move |p| Some(place(p * 100.)));
        self.out.shade = None;
        for c in &CREASES[k] {
            let points: Vec<Pos2> = c.iter().map(|p| place(*p)).collect();
            self.out.stroke(&points, false, 2.2 * size * u, crease);
        }
        self.out.dim(mark, &|_| m.seen);
    }
}

#[test]
fn every_move_of_the_chess_song_is_legal() {
    use crate::chess_engine::{square_name, Position};
    let mut now = Position::start();
    let mut last = -1.;
    for line in STORY.lines().filter(|l| !l.is_empty()) {
        let words: Vec<&str> = line.split(' ').collect();
        let at: f32 = words[0].parse().unwrap();
        match words[1] {
            "=" => {
                let castle = if words[2].starts_with('5') { "-" } else if words[2].contains("1rk1/") { "KQ" } else { "KQkq" };
                now = Position::read(&format!("{} w {castle} - 0 1", words[2])).expect(line);
                // (What the song says White should have done instead of the rook's move.)
                assert!(castle != "KQ" || now.legal().iter().any(|m| square_name(m.from) == "e1" && square_name(m.to) == "g1"));
            }
            "go" => for step in &words[3..] {
                let found = now.legal().into_iter().find(|m| square_name(m.from) == step[..2] && square_name(m.to) == step[2..4] && m.becomes.is_none_or(|k| step.len() > 4 && k == Kind::Queen));
                now = now.after(found.unwrap_or_else(|| panic!("{step} in {line}")));
                if step.len() > 4 {
                    assert!(now.legal().is_empty() && now.check(), "mate at the end of {line}");
                }
            },
            "bar" | "view" => {}
            _ => assert!(words[1].parse::<f32>().unwrap() > at, "{line}"),
        }
        // (Moves, positions, the bar and the view each in their order.)
        if ["=", "go"].contains(&words[1]) {
            assert!(at > last, "{line}");
            last = at;
        }
    }
    for turns in [&TOLD.bar.iter().map(|k| k.0).collect::<Vec<_>>(), &TOLD.view.iter().map(|k| k.0).collect()] {
        assert!(turns.is_sorted(), "{turns:?}");
    }
    // Everybody stands on a square of his own at any time.
    for t in (60..1250).map(|t| 0.1 * t as f32) {
        let men: Vec<_> = TOLD.men.iter().map(|m| m.now(t)).filter(|m| m.2 > 0.99 && m.1 < 0.01).collect();
        for (i, m) in men.iter().enumerate() {
            assert!(men[..i].iter().all(|o| (o.0 - m.0).length() > 0.4), "two at {:?} at {t:.1} s", m.0);
        }
    }
}
