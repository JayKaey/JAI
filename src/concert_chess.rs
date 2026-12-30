//! "Rook B1": a board on which the song's own moves are played as they are sung. The story runs by
//! the squares the song names, so it keeps up with whichever timing of its words was found.
use super::*;
use crate::chess_engine::{square_of, Kind};
use std::sync::LazyLock;

/// The squares it names, and when by the usual timing of its words (s): `STORY` goes by that.
pub(super) const NAMED: [(&str, f32); 15] = [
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

const LIGHT: u32 = 0xEFD8B2;
const DARK: u32 = 0xA87448;
/// The dark round the table.
const HALL: u32 = 0x0B0705;
const GOOD: u32 = 0x9BD84A;
const BAD: u32 = 0xFA412D;
const IDEA: u32 = 0xFFB52E;
/// How long a move takes (s).
const MOVES: f32 = 0.34;
/// How long the shutter is open (s): what goes fast is drawn as a blur of its way.
const OPEN: f32 = 1. / 40.;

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
                let wait = if at < 1. { 0.5 * to.x + 0.11 * (3.5 - (to.y - 4.).abs()) } else { 0.02 * to.x };
                self.men[i].keys.push(Key { at: at + wait, takes: if stood { 0.8 } else { 0.6 }, to, there: true });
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
        let (there, way) = (at + MOVES, to - from);
        let Some(kind_of) = self.on(from).map(|m| m.kind) else { return };
        // (A longer way takes longer. He stands when the song has him there, so he sets out earlier.)
        let takes = if kind_of == Kind::Knight { 0.52 } else { (0.38 + 0.045 * way.length()).min(0.6) };
        let at = there - takes;
        if let Some(taken) = self.on(to) {
            // (Knocked off by whoever comes.)
            taken.keys.push(Key { at: there - 0.2 * takes, takes: 0.55, to: to + way.normalized() * 1.3, there: false });
            self.marks.push(Mark { from: there - 0.12 * takes, to: there + 1.2, what: "burst", on: vec![&step[2..4]] });
        }
        let Some(man) = self.on(from) else { return };
        man.keys.push(Key { at, takes, to, there: true });
        let (white, castles) = (man.white, man.kind == Kind::King && (to.x - from.x).abs() > 1.5);
        self.went.push((at, [from, to]));
        if castles {
            let side = if to.x > from.x { (7.5, 5.5) } else { (0.5, 3.5) };
            if let Some(rook) = self.on(v(side.0, to.y)) {
                rook.keys.push(Key { at: at + 0.12, takes, to: v(side.1, to.y), there: true });
            }
        }
        if step.len() > 4 {
            self.on(to).expect("the pawn").keys.push(Key { at: there, takes: 0.3, to, there: false });
            self.men.push(Man { kind: kind(&step[4..]), white, keys: vec![Key { at: there, takes: 0.45, to, there: true }] });
            self.marks.push(Mark { from: there + 0.3, to: there + 1.7, what: "burst", on: vec![&step[2..4]] });
        }
    }
}

/// How a hand goes from here to there: it gathers way, and comes to rest.
fn swing(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * x * (x * (6. * x - 15.) + 10.)
}

/// A knock `d` seconds ago: quickly there, and gone.
fn knock(d: f32) -> f32 {
    if d > 0. { d / 0.06 * (1. - d / 0.06).exp() } else { 0. }
}

/// Eased from one value to the next.
pub(super) fn turned<const N: usize>(turns: &[(f32, [f32; N])], t: f32, takes: f32) -> [f32; N] {
    let mut now = turns[0].1;
    for (at, to) in turns.iter().take_while(|k| k.0 <= t) {
        let x = swing((t - at) / takes);
        now = std::array::from_fn(|i| mix(now[i], to[i], x));
    }
    now
}

/// Where the story is at `t` of the song: between the squares it named and those it will.
pub(super) fn clock(score: &Score, t: f32, names: &[(&str, f32)]) -> f32 {
    let (mut from, mut off, mut before) = (0, 0., None::<(f32, f32)>);
    for &(square, told) in names {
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
    /// Sine and cosine of how steeply it looks down.
    down: (f32, f32),
}

impl Eye {
    /// In the show, and how far off it is (squares).
    const DOWN: (f32, f32) = (0.74, 0.673);
    const FAR: f32 = 12.;

    /// Where a point of the board is seen, `high` above it, and how large a square is there.
    fn on(&self, p: Vec2, high: f32) -> (Vec2, f32) {
        self.seen(self.turn * (p - self.to), high)
    }

    /// The same for a point as far from the middle of the view as `q`, along and across it.
    fn seen(&self, q: Vec2, high: f32) -> (Vec2, f32) {
        // (What is high would lean outwards near the edges, as in a wide lens: a quarter of that is enough.)
        let s = self.scale / (1. + (q.y * self.down.1 - 0.25 * high * self.down.0) / Self::FAR).max(0.2);
        (self.mid + v(q.x, -(q.y * self.down.0 + high * self.down.1)) * s, s)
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
            _ => {}
        }
    }
    all
}

/// How many sides a turned man has.
const ROUND: usize = 24;

/// The men as they are turned: from the foot up, how far from the middle and how high (squares), an edge
/// between two runs. The last number is how much higher a tooth of it stands.
type Turned = &'static [&'static [(f32, f32, f32)]];
const LATHE: [Turned; 6] = [
    &[&[(0.29, 0., 0.), (0.305, 0.02, 0.), (0.305, 0.06, 0.), (0.285, 0.085, 0.)], &[(0.25, 0.09, 0.), (0.25, 0.11, 0.), (0.205, 0.15, 0.), (0.145, 0.22, 0.), (0.11, 0.3, 0.), (0.095, 0.42, 0.)],
      &[(0.095, 0.42, 0.), (0.17, 0.435, 0.), (0.178, 0.452, 0.), (0.16, 0.472, 0.), (0.1, 0.482, 0.)], &[(0.103, 0.5, 0.), (0.132, 0.545, 0.), (0.137, 0.587, 0.), (0.128, 0.63, 0.), (0.1, 0.675, 0.), (0.055, 0.708, 0.), (0., 0.72, 0.)]],
    &[&[(0.32, 0., 0.), (0.335, 0.02, 0.), (0.335, 0.065, 0.), (0.315, 0.09, 0.)], &[(0.275, 0.095, 0.), (0.27, 0.125, 0.), (0.235, 0.16, 0.), (0.215, 0.185, 0.)], &[(0.215, 0.185, 0.), (0., 0.2, 0.)]],
    &[&[(0.31, 0., 0.), (0.325, 0.02, 0.), (0.325, 0.065, 0.), (0.305, 0.09, 0.)], &[(0.265, 0.095, 0.), (0.262, 0.12, 0.), (0.215, 0.165, 0.), (0.15, 0.25, 0.), (0.113, 0.38, 0.), (0.098, 0.6, 0.)],
      &[(0.098, 0.6, 0.), (0.18, 0.615, 0.), (0.19, 0.635, 0.), (0.17, 0.655, 0.), (0.11, 0.665, 0.)], &[(0.11, 0.67, 0.), (0.15, 0.72, 0.), (0.168, 0.785, 0.), (0.155, 0.855, 0.), (0.115, 0.92, 0.), (0.035, 0.985, 0.)],
      &[(0.035, 0.985, 0.), (0.052, 1.01, 0.), (0.046, 1.035, 0.), (0., 1.055, 0.)]],
    &[&[(0.325, 0., 0.), (0.342, 0.02, 0.), (0.342, 0.07, 0.), (0.32, 0.095, 0.)], &[(0.285, 0.1, 0.), (0.282, 0.13, 0.), (0.24, 0.175, 0.), (0.205, 0.26, 0.), (0.19, 0.4, 0.), (0.195, 0.56, 0.)],
      &[(0.195, 0.56, 0.), (0.25, 0.58, 0.), (0.268, 0.61, 0.)], &[(0.268, 0.61, 0.), (0.27, 0.72, 0.12)], &[(0.27, 0.72, 0.12), (0.19, 0.72, 0.12)], &[(0.19, 0.72, 0.12), (0.185, 0.71, 0.)], &[(0.185, 0.71, 0.), (0., 0.71, 0.)]],
    &[&[(0.335, 0., 0.), (0.35, 0.02, 0.), (0.35, 0.075, 0.), (0.33, 0.1, 0.)], &[(0.29, 0.105, 0.), (0.287, 0.135, 0.), (0.235, 0.185, 0.), (0.165, 0.29, 0.), (0.125, 0.44, 0.), (0.108, 0.7, 0.)],
      &[(0.108, 0.7, 0.), (0.2, 0.715, 0.), (0.21, 0.735, 0.), (0.19, 0.757, 0.), (0.12, 0.767, 0.)], &[(0.118, 0.77, 0.), (0.132, 0.83, 0.), (0.17, 0.92, 0.), (0.232, 1., 0.065)], &[(0.232, 1., 0.065), (0.18, 0.985, 0.)],
      &[(0.18, 0.985, 0.), (0.12, 1.03, 0.), (0.05, 1.055, 0.)], &[(0.045, 1.055, 0.), (0.072, 1.09, 0.), (0.066, 1.13, 0.), (0., 1.16, 0.)]],
    &[&[(0.345, 0., 0.), (0.36, 0.02, 0.), (0.36, 0.08, 0.), (0.34, 0.105, 0.)], &[(0.3, 0.11, 0.), (0.297, 0.145, 0.), (0.245, 0.195, 0.), (0.175, 0.3, 0.), (0.135, 0.46, 0.), (0.118, 0.76, 0.)],
      &[(0.118, 0.76, 0.), (0.21, 0.775, 0.), (0.222, 0.797, 0.), (0.2, 0.82, 0.), (0.13, 0.83, 0.)], &[(0.128, 0.835, 0.), (0.142, 0.9, 0.), (0.18, 1., 0.), (0.212, 1.07, 0.)], &[(0.212, 1.07, 0.), (0.17, 1.115, 0.), (0.09, 1.145, 0.), (0.035, 1.155, 0.)]],
];

struct Ring {
    r: f32,
    /// How high, between two teeth and on one.
    high: [f32; 2],
    /// White's colours all round, and Black's.
    tones: [[Color32; ROUND + 1]; 2],
}

/// Which way each side of a man looks, and whether a tooth stands there.
static AROUND: LazyLock<[[(Vec2, usize); ROUND + 1]; 6]> = LazyLock::new(|| std::array::from_fn(|k| std::array::from_fn(|i| {
    // (A rook's six teeth are upright, the queen's twelve are points.)
    let (at, tooth) = if k == Kind::Rook as usize { ((i / 4) as f32 * 4. + [0., 2.1, 2.3, 3.8][i % 4], i % 4 < 2) } else { (i as f32, i % 2 == 0) };
    (Vec2::angled(TAU * at / ROUND as f32), usize::from(tooth))
})));

/// The sides of a ring: only where a rook has teeth they are not all as wide.
fn sides(k: usize, teeth: bool) -> &'static [(Vec2, usize); ROUND + 1] {
    &AROUND[if teeth { k } else { 0 }]
}

/// Where each kind shines: the middle of a ball of it, how high and how large.
const GLEAMS: [&[(f32, f32)]; 6] = [&[(0.587, 0.137), (0.12, 0.23)], &[(0.09, 0.27)], &[(0.79, 0.165), (0.13, 0.24)], &[(0.13, 0.26), (0.5, 0.19)], &[(1.1, 0.07), (0.14, 0.26), (0.68, 0.17)], &[(0.14, 0.27), (0.74, 0.18), (1.06, 0.16)]];

static TURNED: LazyLock<[Vec<Ring>; 6]> = LazyLock::new(|| std::array::from_fn(|k| LATHE[k].iter().flat_map(|run| {
    (0..run.len()).map(move |i| {
        let (r, high, tooth) = run[i];
        let (a, b) = (run[i.saturating_sub(1)], run[(i + 1).min(run.len() - 1)]);
        let out = v(b.1 - a.1, a.0 - b.0).normalized();
        // (Darker at the foot, and inside a rook.)
        let open = if k == Kind::Rook as usize && r < 0.2 && high > 0.7 { 0.5 } else { 0.6 + 0.4 * smooth(high / 0.25) };
        Ring { r, high: [high, high + tooth], tones: [true, false].map(|white| sides(k, tooth > 0.).map(|(way, _)| tint(white, [out.x * way.x, out.x * way.y, out.y], open))) }
    })
}).collect()));

/// The colour of polished wood that looks towards `n` (to the right, away from us, up), under the lamp to the
/// left over us.
fn tint(white: bool, n: [f32; 3], open: f32) -> Color32 {
    let to = |way: [f32; 3]| n[0] * way[0] + n[1] * way[1] + n[2] * way[2];
    let (day, shine, rim) = ((0.5 + 0.5 * to([-0.55, -0.35, 0.76])).max(0.).powf(1.35) * open, to([-0.29, -0.539, 0.791]).max(0.).powi(24), (1. - to([0., -0.673, 0.74]).max(0.)).powi(3));
    let ([body, dark], gleam, edge) = if white { ([0xFFF3DC, 0x6A4A30].map(ink), 0.8, 0.08) } else { ([0x7A5540, 0x0D0705].map(ink), 0.6, 0.3) };
    blend(blend(blend(dark, body, day), ink(0xFFF4E0), gleam * shine), ink(0xFFC48A), edge * rim)
}

/// The knight's head from the side, as `type_::drawn` reads it, and the lines on it.
static HORSE: LazyLock<(String, Vec<Vec<Vec2>>)> = LazyLock::new(|| {
    let [head, _, on_it] = crate::chess_look::SHAPES[Kind::Knight as usize];
    (lines(head).iter().flat_map(|line| line.iter().enumerate().map(|(i, p)| format!("{} {} {} ", if i == 0 { "M" } else { "L" }, p.x, p.y))).collect(), lines(on_it))
});

/// A man as he stands now.
/// How high he is, in squares.
fn tall(kind: Kind) -> f32 {
    TURNED[kind as usize].last().map_or(0., |ring| ring.high[0]) + if kind == Kind::Knight { 0.75 } else { 0. }
}

/// The board of his chess window in depth: the same wood and the same turned men. Where something is, is told in
/// points of the flat board `r`, the viewer's side below.
pub(crate) struct Deep {
    r: Rect,
    eye: Eye,
}

/// A man on it: where the middle of his foot is on the flat board, how high he is held (squares), how far he leans
/// over, and how much is seen of him.
pub(crate) struct Placed {
    pub kind: Kind,
    pub white: bool,
    pub at: Pos2,
    pub lift: f32,
    pub tip: f32,
    pub seen: f32,
}

impl Deep {
    pub(crate) fn new(r: Rect) -> Self {
        Self { r, eye: Eye { to: v(4., 4.), turn: Rot2::IDENTITY, mid: v(0., -0.072 * r.height()), scale: r.width() / 11.6, down: (0.87, 0.493) } }
    }

    /// Where a point of the flat board is seen, `high` above it, and how large a square is there.
    pub(crate) fn seen(&self, flat: Pos2, high: f32) -> (Pos2, f32) {
        let p = (flat - self.r.min) * (8. / self.r.width());
        let (at, s) = self.eye.on(v(p.x, 8. - p.y), high);
        (self.r.center() + at, s)
    }

    /// The point of the flat board that is seen there.
    pub(crate) fn flat(&self, seen: Pos2) -> Pos2 {
        let (q, (sin, cos), scale) = (seen - self.r.center() - self.eye.mid, self.eye.down, self.eye.scale);
        let y = -q.y / (scale * sin + q.y * cos / Eye::FAR);
        let p = v(q.x * (1. + y * cos / Eye::FAR) / scale, y) + self.eye.to;
        self.r.min + v(p.x, 8. - p.y) * (self.r.width() / 8.)
    }

    /// Whether a man there is seen at this point: he hides what lies behind him.
    pub(crate) fn hides(&self, at: Pos2, kind: Kind, point: Pos2) -> bool {
        let ((foot, s), (head, _)) = (self.seen(at, 0.), self.seen(at, tall(kind)));
        (point.x - foot.x).abs() < 0.3 * s && (head.y..foot.y + 0.25 * s).contains(&point.y)
    }

    /// The square in which the signs about a man there stand, upright before him.
    pub(crate) fn beside(&self, at: Pos2) -> Rect {
        let (mid, s) = self.seen(at, 0.6);
        Rect::from_center_size(mid, Vec2::splat(0.9 * s))
    }

    /// The bare board on its table, its squares in these colours (light and dark). `names`: whether White is below.
    pub(crate) fn board(&self, p: &Painter, squares: [Color32; 2], grain: bool, names: Option<bool>) {
        type Kept = ((Rect, f32, [Color32; 2], bool, Option<bool>), eframe::egui::Mesh);
        // (It stands still while the men move: drawn once and kept, until it is another one.)
        thread_local!(static KEPT: std::cell::RefCell<Option<Kept>> = const { std::cell::RefCell::new(None) });
        let this = (self.r, p.ctx().pixels_per_point(), squares, grain, names);
        if let Some(mesh) = KEPT.with_borrow(|kept| kept.as_ref().filter(|(of, _)| *of == this).map(|(_, mesh)| mesh.clone())) {
            p.add(mesh);
            return;
        }
        let mesh = self.drawn(p, |art, eye| {
            let half = self.r.size() * 0.5;
            art.wash(Vec2::ZERO, half * 2., ink(HALL), ink(0x26180D));
            art.board(eye, squares, grain, std::slice::from_ref(eye));
            art.halo(v(-0.3 * half.x, 0.1 * half.y), v(2.6, 1.3) * eye.scale, a(ink(0xFFEBCB), 0.16));
            for i in 0..8usize {
                let Some(white) = names else { break };
                let k = if white { i } else { 7 - i };
                for (name, at) in [(&"abcdefgh"[k..=k], v(i as f32 + 0.5, -0.33)), (&"12345678"[k..=k], v(-0.33, i as f32 + 0.5))] {
                    let (at, s) = eye.on(at, 0.);
                    art.label(Face::Heavy, name, at, 0.3 * s, ink(0xD9CDA8));
                }
            }
        });
        let mesh = mesh.whole();
        KEPT.set(Some((this, mesh.clone())));
        p.add(mesh);
    }

    /// The men, those farther off first.
    pub(crate) fn men(&self, p: &Painter, mut men: Vec<Placed>) {
        men.sort_by(|a, b| a.at.y.total_cmp(&b.at.y));
        let cell = self.r.width() / 8.;
        let men: Vec<(Stands, Color32)> = men
            .iter()
            .map(|m| {
                let at = (m.at - self.r.min) / cell;
                let at = v(at.x, 8. - at.y);
                (Stands { kind: m.kind, white: m.white, at, lift: m.lift, turn: m.tip, squash: 0., seen: m.seen, ghost: None }, blend(WHITE, BLACK, (0.045 * (at - self.eye.to).length()).min(0.5)))
            })
            .collect();
        self.drawn(p, |art, eye| {
            for (m, lamp) in &men {
                art.mirrored(eye, m, *lamp);
            }
            for (m, lamp) in &men {
                art.man(eye, m, *lamp, 1.);
            }
        })
        .paint(p);
    }

    fn drawn(&self, p: &Painter, draw: impl FnOnce(&mut Art<'_>, &Eye)) -> Canvas {
        let mut out = Canvas::new(p);
        draw(&mut Art { out: &mut out, mid: self.r.center(), u: 1., t: 0., cues: Cues::default() }, &self.eye);
        out
    }
}

struct Stands {
    kind: Kind,
    white: bool,
    at: Vec2,
    lift: f32,
    turn: f32,
    /// How much he is pressed together (below nought: drawn out).
    squash: f32,
    seen: f32,
    /// The colour of what is only thought of.
    ghost: Option<u32>,
}

impl Man {
    /// Where he is at `t`, how high above the board, how much of him is there, how far he leans and is
    /// pressed together.
    fn now(&self, t: f32) -> (Vec2, f32, f32, f32, f32) {
        let (mut at, mut lift, mut there, mut lean, mut squash) = (self.keys[0].to, 0., 0., 0., 0.);
        for (i, key) in self.keys.iter().enumerate().take_while(|(_, k)| k.at <= t) {
            let x = ((t - key.at) / key.takes).clamp(0., 1.);
            // (What lands gives a little.)
            let gives = |hard: f32, since: f32| if since > 0. { hard * (-10. * since).exp() * (25. * since).cos() } else { 0. };
            if i == 0 || there < 0.01 && key.there {
                // (He drops out of the dark, and hops once.)
                let hop = (x - 0.74) / 0.26;
                (at, lean) = (key.to, 0.);
                lift = if hop < 0. { 2.6 * (1. - (x / 0.74).powi(2)) } else { 0.6 * hop * (1. - hop) };
                squash = if hop < 0. { -0.1 * x } else { gives(0.13, t - key.at - 0.74 * key.takes) };
                there = smooth(3. * x);
                continue;
            }
            let way = key.to - at;
            if key.there {
                // (Lifted, carried over, put down: what is above his foot lags behind, and swings on.)
                let high = if self.kind == Kind::Knight { 0.95 } else { (0.11 * way.length()).min(0.42) };
                lift = high * (PI * x.powf(0.85)).sin().max(0.);
                lean = (-0.75 * way.x * x * (1. - x) * (1. - 2. * x)).clamp(-0.22, 0.22);
                squash = gives(0.24 * high, t - key.at - key.takes);
                at += way * swing(x);
                there = mix(there, 1., smooth(3. * x));
            } else {
                let out = 1. - (1. - x).powi(2);
                (lift, lean, squash) = ((PI * x).sin() * 0.7 * way.length().min(1.), 1.5 * out * way.length().min(1.) * if way.x < 0. { -1. } else { 1. }, 0.);
                at += way * out;
                there *= 1. - smooth(1.5 * x - 0.5);
            }
        }
        (at, lift, there, lean, squash)
    }
}

impl Art<'_> {
    /// "Rook B1".
    pub(super) fn chess(&mut self, h: Vec2) {
        let (t, free, story) = (self.t, self.cues.free, &*TOLD);
        let all = |what: &'static str| story.marks.iter().filter(move |m| m.what == what);
        let on_at = |what: &'static str, t: f32| all(what).filter(move |m| m.from <= t && t < m.to);
        let on = |what: &'static str| on_at(what, t);
        // How far something that shows for a while has come in (and is not yet going).
        let shows = |m: &Mark| smooth((t - m.from) / 0.22) * smooth((m.to - t) / 0.22);
        // A dark hall, one lamp over the table.
        self.wash(Vec2::ZERO, h * 2., ink(HALL), ink(0x26180D));
        self.halo(v(0., 0.3 * h.y), v(1.9, 1.1) * h.y, a(ink(0xD79A55), 0.36));
        for (wide, strong) in [(0.62, 0.1), (0.34, 0.12)] {
            self.ray(v(0., -1.25 * h.y), v(0., 1.9 * h.y), wide, a(ink(0xFFE9C4), strong));
        }
        let eye_at = |t: f32| {
            let [file, rank, near, turn] = turned(&story.view, t, 1.6);
            let spin: f32 = on_at("spin", t).map(|m| 360. * swing((t - m.from) / (m.to - m.from))).sum();
            let landed: f32 = all("stomp").map(|m| knock(t - m.to)).sum::<f32>() + 0.3 * all("burst").map(|m| knock(t - m.from)).sum::<f32>();
            let shake = 0.012 * h.y * (on_at("shake", t).map(|m| (m.to - t) / (m.to - m.from)).sum::<f32>() + 1.5 * landed);
            // (It follows whoever moves a little, and nods at a blow.)
            let to = v(file, rank);
            let after: Vec2 = story.went.iter().filter(|w| w.1[0].x > 0. && t > w.0 && t < w.0 + 1.5).fold(Vec2::ZERO, |sum, w| sum + (w.1[1] - to) * 0.09 * (PI * (t - w.0) / 1.5).sin().powi(2));
            Eye {
                to: to + after,
                turn: Rot2::from_angle((turn + spin + 2.2 * (0.23 * t).sin()).to_radians()),
                mid: v(shake * (61. * t).sin(), if h.x > 0.9 * h.y { 0.14 } else { 0.24 } * h.y + shake * (47. * t).cos()),
                scale: near * (1. + 0.02 * landed) * (0.176 * h.y).min(0.168 * h.x),
                down: Eye::DOWN,
            }
        };
        let (eye, was) = (eye_at(t), eye_at(t - OPEN));
        // How often what goes this far while the shutter is open is drawn, and how strongly each time.
        let u = self.u;
        let times = |far: f32| (far * u / 3.5).round().clamp(1., 9.) as usize;
        let since = |k: usize, n: usize| t - OPEN * k as f32 / n as f32;
        let lamp = |p: Vec2, c: u32| blend(ink(c), BLACK, (0.045 * (p - eye.to).length()).min(0.5));
        let whole = Vec2::splat(0.5);
        let n = times([v(0., 0.), v(8., 0.), v(8., 8.), v(0., 8.)].iter().map(|p| (eye.on(*p, 0.).0 - was.on(*p, 0.).0).length()).fold(0., f32::max));
        self.board(&eye, [LIGHT, DARK].map(ink), true, &(0..n).rev().map(|k| eye_at(since(k, n))).collect::<Vec<_>>());
        // (The lamp on the polish.)
        self.halo(v(-0.16 * h.x, 0.22 * h.y), v(2.6, 1.1) * eye.scale, a(ink(0xFFEBCB), 0.2));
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
        let pose = |m: &Man, t: f32| {
            let (mut at, mut lift, seen, mut turn, mut squash) = m.now(t);
            let here = |k: &&Mark| (square(k.on[0]) - at).length() < 0.1;
            // (He tips over slowly, then faster, and rocks once he lies.)
            turn += all("fall").filter(|k| k.from <= t && m.white).find(here).map_or(0., |k| { let y = (t - k.from) / 0.75; if y < 1. { 1.5 * y.powf(2.6) } else { 1.5 - 0.16 * (7. * (y - 1.)).sin().abs() * (-3.5 * (y - 1.)).exp() } });
            if let Some(k) = all("stomp").filter(|k| k.from <= t && t < k.to + 0.6).find(here) {
                let x = (t - k.from) / (k.to - k.from);
                lift += (6. * x * (1. - x)).max(0.);
                squash += if x < 1. { -0.16 * (1. - 2. * x).abs() } else { 0.3 * (-8. * (t - k.to)).exp() * (20. * (t - k.to)).cos() };
            }
            if !m.white {
                let laugh: f32 = on_at("laugh", t).map(|m| smooth((t - m.from) / 0.22) * smooth((m.to - t) / 0.22)).sum();
                let beat = (7. * t + 0.8 * at.x).sin();
                (lift, turn, squash) = (lift + 0.3 * laugh * beat.abs(), turn + 0.09 * laugh * (3.5 * t + 0.4 * at.x).sin(), squash + 0.07 * laugh * (1. - 2. * beat.abs()));
            }
            if on_at("shiver", t).any(|k| here(&k)) {
                at.x += 0.05 * (43. * t).sin();
            }
            (seen > 0.01).then_some(Stands { kind: m.kind, white: m.white, at, lift, turn, squash, seen, ghost: None })
        };
        let mut men: Vec<(Stands, Option<&Man>)> = story.men.iter().filter_map(|m| Some((pose(m, t)?, Some(m)))).collect();
        men.extend(on("ghost").map(|m| (Stands { kind: kind(m.on[0]), white: m.on[0] != "q", at: square(m.on[1]), lift: 0.12 + 0.06 * (3. * t).sin(), turn: 0.05 * (2.1 * t).sin(), squash: 0., seen: 0.7 * shows(m), ghost: Some(if m.on[0] == "q" { BAD } else { GOOD }) }, None)));
        men.sort_by(|a, b| (eye.turn * b.0.at).y.total_cmp(&(eye.turn * a.0.at).y));
        // (His foot and his head, as they are seen.)
        let ends = |eye: &Eye, m: &Stands| { let (foot, s) = eye.on(m.at, 0.); let foot = foot - v(0., m.lift * s); [foot, foot + Rot2::from_angle(m.turn) * v(0., -0.8 * s)] };
        for (m, _) in &men {
            self.mirrored(&eye, m, lamp(m.at, 0xFFFFFF));
        }
        for (m, man) in &men {
            let before = man.and_then(|man| pose(man, t - OPEN));
            let n = before.map_or(1, |b| { let (now, then) = (ends(&eye, m), ends(&was, &b)); times((now[0] - then[0]).length().max((now[1] - then[1]).length())) });
            let mark = self.out.mark();
            self.man(&eye, m, lamp(m.at, 0xFFFFFF), 1. / n as f32);
            if n > 1 {
                let foot = ends(&eye, m)[0];
                let way: Vec<Vec2> = (0..n).rev().filter_map(|k| Some((ends(&eye_at(since(k, n)), &pose((*man)?, since(k, n))?)[0] - foot) * u)).collect();
                self.out.smear(mark, &way);
            }
        }
        for m in on("arrow") {
            let c = ink(match m.on[0] { "good" => GOOD, "bad" => BAD, _ => IDEA });
            let [from, to] = [m.on[1], m.on[2]].map(square);
            self.arrow(&eye, from, from + (to - from) * spring(t - m.from, 0.34, 0.72), a(c, 0.82 * shows(m)));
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
            self.box_at(v(x, 0.5 * (top + low)), v(0.056 * h.y, low - top + 8.), 7., ink(0x0C0805));
            self.box_at(v(x, 0.5 * (top + low)), v(0.044 * h.y, low - top), 4., ink(0x3A3A36));
            self.box_at(v(x, 0.5 * (line + low)), v(0.044 * h.y, low - line), 4., ink(0xF2F2EC));
            self.rect(v(x, 0.5 * (top + low)), v(0.056 * h.y, 2.), ink(BAD));
        }
        for i in 0..26 {
            // (Dust in the light.)
            let f = (0.03 * t * (0.6 + rnd(i, 3)) + rnd(i, 4)).fract();
            let p = v((rnd(i, 5) - 0.5) * 2.4 + 0.08 * (0.5 * t + i as f32).sin(), 1.1 - 2.1 * f) * h.y;
            self.dot(p, 1.2 + 1.6 * rnd(i, 6), a(ink(0xFFF1DA), 0.4 * (PI * f).sin()));
        }
        // The words stand in the dark over it.
        let dark = |alpha: f32| a(ink(HALL), alpha * (1. - 0.6 * free));
        self.wash(v(0., -0.77 * h.y), v(2. * h.x, 0.46 * h.y), dark(0.84), dark(0.66));
        self.wash(v(0., -0.44 * h.y), v(2. * h.x, 0.2 * h.y), dark(0.66), dark(0.));
    }

    /// The table, and the board on it in these colours (its light squares and its dark ones): a frame of four pieces
    /// with an inlay, the dark squares as one and the light ones on them, each with its own grain. `blurs`: the light
    /// ones are smeared over what these eyes see.
    fn board(&mut self, eye: &Eye, [light, dark]: [Color32; 2], grain: bool, blurs: &[Eye]) {
        let (mid, u) = (self.mid, self.u);
        let lamp = |p: Vec2, c: Color32| blend(c, BLACK, (0.045 * (p - eye.to).length()).min(0.5));
        let edge = |a: f32| [v(-a, -a), v(8. + a, -a), v(8. + a, 8. + a), v(-a, 8. + a)];
        let table: Vec<Pos2> = (0..56).map(|i| mid + eye.on(v(4., 4.) + Vec2::angled(TAU * i as f32 / 56.) * 8.6, -0.6).0 * u).collect();
        self.out.fill(&table, ink(0x1D1009));
        self.out.stroke(&table, true, 0.05 * eye.scale * u, a(ink(0xFFC98A), 0.22));
        let foot = eye.on(v(4., 4.), -0.6).0;
        self.halo(foot, v(9.6, 7.4) * eye.scale, a(ink(0xC98A4C), 0.3));
        self.halo(foot + v(0.5, 0.5) * eye.scale, v(8.4, 6.2) * eye.scale, a(BLACK, 0.85));
        // (Its sides, and the light on the edge they share with the top.)
        for i in 0..4 {
            let [from, to] = [edge(0.62)[i], edge(0.62)[(i + 1) % 4]];
            for (top, low, c) in [(0., -0.24, 0x4A2B17), (-0.24, -0.6, 0x2B170C)] {
                self.shape([eye.on(from, top).0, eye.on(to, top).0, eye.on(to, low).0, eye.on(from, low).0], lamp((from + to) * 0.5, ink(c)));
            }
        }
        self.shape(edge(0.05).map(|p| eye.on(p, 0.).0), ink(0x140B06));
        self.out.net(9, 9, &|x, y| { let p = v(8. * x, 8. * y); (mid + eye.on(p, 0.).0 * u, lamp(p, dark)) });
        let (whole, n) = (Vec2::splat(0.5), blurs.len());
        let strong = if n == 1 { 1. } else { 1. - 0.03f32.powf(1. / n as f32) };
        for eye in blurs {
            for i in (0..64).filter(|i| (i % 8 + i / 8) % 2 == 1) {
                let p = v((i % 8) as f32 + 0.5, (i / 8) as f32 + 0.5);
                self.shape(eye.quad(p, whole), a(lamp(p, light), strong));
            }
        }
        for i in 0..64 {
            let (corner, pale) = (v((i % 8) as f32, (i / 8) as f32), (i % 8 + i / 8) % 2 == 1);
            self.shape(eye.quad(corner + whole, whole), a(if rnd(i, 60) < 0.5 { BLACK } else { ink(0xFFE2B8) }, 0.09 * rnd(i, 61)));
            for k in 0..if grain { 5 } else { 0 } {
                let (x, bow) = (0.04 + 0.19 * (k as f32 + 0.85 * rnd(i, 62 + k)), 0.06 * (rnd(i, 72 + k) - 0.5));
                let points = [0.02, 0.35, 0.68, 0.98].map(|y: f32| { let x = x + bow * (PI * y).sin(); self.at(eye.on(corner + if pale { v(x, y) } else { v(y, x) }, 0.).0) });
                self.out.stroke(&points, false, (0.006 + 0.026 * rnd(i, 82 + k)) * eye.scale * u, a(ink(if pale { 0x9A6B3C } else { 0x4E2C14 }), (0.1 + 0.12 * rnd(i, 92 + k)) / n as f32));
            }
        }
        for i in 0..4 {
            let [a1, b1, b2, a2] = [edge(0.62)[i], edge(0.62)[(i + 1) % 4], edge(0.05)[(i + 1) % 4], edge(0.05)[i]];
            // (Which of the four lie towards the lamp.)
            let way = eye.turn * (a1 + b1 - v(8., 8.)).normalized();
            let c = lamp((a1 + b1) * 0.5, ink(0x5B3720));
            self.shape([a1, b1, b2, a2].map(|p| eye.on(p, 0.).0), blend(c, if way.x + 0.6 * way.y < 0. { ink(0xFFD9A8) } else { BLACK }, 0.14));
            for k in 0..4 {
                let (x, long) = (0.1 + 0.2 * (k as f32 + 0.6 * rnd(k, 40 + i as u32)), 0.1 + 0.7 * rnd(k, 50 + i as u32));
                let put = |along: f32, x: f32| { let (p, q) = (a1 + (b1 - a1) * along, a2 + (b2 - a2) * along); self.at(eye.on(p + (q - p) * x, 0.).0) };
                let line = [put(long * 0.5, x), put(0.5 * long + 0.45, x + 0.03)];
                self.out.stroke(&line, false, 0.022 * eye.scale * u, a(BLACK, 0.16));
            }
        }
        let round = |r: f32| edge(r).map(|p| mid + eye.on(p, 0.).0 * u);
        self.out.stroke(&round(0.6), true, 0.03 * eye.scale * u, a(ink(0xFFD9A8), 0.5));
        self.out.stroke(&round(0.1), true, 0.045 * eye.scale * u, lamp(v(4., 4.), ink(0xD8A650)));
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

    /// A soft light or shadow of a man (so many that `halo` would be too dear).
    fn glow(&mut self, centre: Vec2, r: Vec2, c: Color32) {
        let (p, r) = (self.at(centre), r * self.u);
        self.out.net(13, 4, &|x, y| (p + r * y * Vec2::angled(TAU * x), a(c, (1. - y * y).powi(2))));
    }

    /// What the polish shows of a man.
    fn mirrored(&mut self, eye: &Eye, m: &Stands, lamp: Color32) {
        let (rings, q, k) = (&TURNED[m.kind as usize], eye.turn * (m.at - eye.to), m.kind as usize);
        let low = rings.iter().take_while(|ring| ring.high[0] < 0.5).count();
        let (mid, u, lit) = (self.mid, self.u, f32::from(lamp.r()) / 255. * m.seen * (1. - m.turn.abs()).max(0.) / (1. + 2. * m.lift));
        self.out.net(ROUND / 2 + 1, low, &|x, y| {
            let (i, ring) = ((x * ROUND as f32).round() as usize, &rings[low - 1 - (y * (low - 1) as f32).round() as usize]);
            (mid + eye.seen(q + sides(k, false)[i].0 * ring.r, -m.lift - ring.high[0]).0 * u, a(ring.tones[usize::from(!m.white)][i], 0.3 * lit * (1. - ring.high[0] / 0.5)))
        });
    }

    /// A man as he stands (`still`: less than 1 while he moves, when no eye sees the line about him).
    fn man(&mut self, eye: &Eye, m: &Stands, lamp: Color32, still: f32) {
        let (k, q, mark) = (m.kind as usize, eye.turn * (m.at - eye.to), self.out.mark());
        let (rings, s, lit) = (&TURNED[k], eye.seen(q, 0.).1, f32::from(lamp.r()) / 255.);
        let tall = tall(m.kind);
        // His shadow falls away from the lamp, and is darkest at his foot.
        for (along, r, strong) in [(0.5 * tall, v(0.3 + 0.4 * tall, 0.3), 0.34), (0.05, v(0.44, 0.42), 0.6)] {
            let lies = m.turn.sin();
            let at = eye.seen(q + v(0.72, 0.3) * (along * (1. - lies.abs()) + m.lift) + v(0.5 * tall * lies, 0.), 0.).0;
            self.glow(at, v(r.x + 0.3 * lies.abs(), r.y * eye.down.0) * s * (1. + 0.4 * m.lift), a(BLACK, strong / (1. + 1.6 * m.lift)));
        }
        // (He tips over the edge of his foot.)
        let ((sin, cos), edge, wide) = (m.turn.sin_cos(), 0.33 * m.turn.signum(), 1. + 0.5 * m.squash);
        let (mid, u) = (self.mid, self.u);
        let seat = move |p: Vec2, high: f32| {
            let (x, high) = (p.x * wide - edge, high * (1. - m.squash));
            mid + eye.seen(q + v(edge + x * cos + high * sin, p.y * wide), m.lift + high * cos - x * sin).0 * u
        };
        let tone = move |c: Color32| blend(BLACK, m.ghost.map_or(c, |ghost| blend(c, ink(ghost), 0.6)), 0.42 + 0.58 * lit);
        let (side, rows) = (usize::from(!m.white), (rings.len() - 1) as f32);
        let [line, plain] = if m.white { [0x3A2616, 0xFFF3DC] } else { [0x050302, 0x5A3E2E] }.map(ink);
        // (A little larger and dark behind him: the soft line about him.)
        let (soft, line) = (1.2 / (s * u), tone(line));
        if still > 0.4 {
            self.out.skin(ROUND / 2 + 1, rings.len(), &|x, y| {
                let (i, ring) = ((x * ROUND as f32).round() as usize, &rings[(y * rows).round() as usize]);
                let around = sides(k, ring.high[1] > ring.high[0]);
                (seat(around[i].0 * (ring.r + soft), ring.high[around[i].1] * (1. + soft)), a(line, 0.6 * still))
            });
        }
        self.out.skin(ROUND + 1, rings.len(), &|x, y| {
            let (i, ring) = ((x * ROUND as f32).round() as usize, &rings[(y * rows).round() as usize]);
            let around = sides(k, ring.high[1] > ring.high[0]);
            (seat(around[i].0 * ring.r, ring.high[around[i].1]), tone(ring.tones[side][i]))
        });
        for (high, r) in GLEAMS[k] {
            // (The lamp, as his polish shows it.)
            let at = seat(v(-0.3, -0.56) * *r, high + 0.77 * r) - mid;
            self.glow(at / u, v(0.42, 0.3) * *r * s, a(ink(0xFFFAEE), if m.white { 0.95 } else { 0.6 } * lit));
        }
        match m.kind {
            Kind::Knight => {
                // His head is cut from a board: slices of it, from the far side to ours, the outer ones rounded off.
                let look = eye.turn * Vec2::angled(-0.35);
                let near = if look.x > 0. { v(look.y, -look.x) } else { v(-look.y, look.x) };
                let picture = super::super::super::type_::drawn(&HORSE.0);
                let put = move |p: Vec2, z: f32, more: f32| {
                    let (round, up) = (1. - 0.1 * z.abs().powi(3) + more, (76. - p.y) * 0.0118);
                    seat(look * ((p.x - 51.) * 0.0095 * round) + near * (z * (0.125 - 0.05 * up)), 0.19 + (up - 0.4) * round + 0.4)
                };
                let [top, low, rim] = [[near.x, near.y, 0.7], [near.x, near.y, -0.3], [-0.5, -0.3, 0.8]].map(|n| tone(tint(m.white, n, 1.)));
                for i in -1..7 {
                    let z = (i.max(0) as f32 / 3.) - 1.;
                    let face = i == 6;
                    let c = match i { -1 => a(line, 0.6 * still), _ => blend(low, rim, 0.25 + 0.1 * i as f32) };
                    self.out.shade = Some(Box::new(move |p: Vec2| if face { blend(top, low, (p.y - 0.1) / 0.75) } else { c }));
                    self.out.word(&picture, 0.8 * s * u, WHITE, Blur::None, &|_, _| Some(STILL), &move |p| Some(put(p * 100., z, if i < 0 { 2. * soft } else { 0. })));
                }
                self.out.shade = None;
                for c in &HORSE.1 {
                    let points: Vec<Pos2> = c.iter().map(|p| put(*p, 1., 0.)).collect();
                    self.out.stroke(&points, false, 0.028 * s * u, a(line, 0.8));
                }
            }
            Kind::Bishop => {
                let cut = [seat(v(0.0, -0.12), 0.925), seat(v(0.115, -0.125), 0.8)];
                self.out.stroke(&cut, false, 0.03 * s * u, a(line, 0.85));
            }
            Kind::King => for (more, c) in [(soft, a(line, 0.7)), (0., tone(plain))] {
                for (x, low, high) in [(0.038, 1.14, 1.42), (0.1, 1.25, 1.325)] {
                    let bar = [v(-x - more, high + more), v(x + more, high + more), v(x + more, low - more), v(-x - more, low - more)].map(|p| seat(v(p.x, 0.), p.y));
                    self.out.fill(&bar, c);
                }
            },
            _ => {}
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
