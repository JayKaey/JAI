//! A paper theatre for Horror Skunx. The bird asks, the radio answers and
//! the rooms in the book gradually turn into parts of the machine.
use super::backdrops::ellipse;
use super::*;
use crate::holo::{a, mix as blend};
use std::f32::consts::{PI, TAU};

#[path = "verity_pages.rs"]
mod pages;
#[path = "verity_puppets.rs"]
mod puppets;

// Vocal entrances in the two-minute recording. Anchor the action to the
// beginning of a sung line even when it is split into several phrases.
const ENTRIES: [f32; 33] = [
    2.14, 5.76, 9.26, 13.33, 17.53, 20.16, 25.36, 27.83, 31.96, 34.26, 38.06, 41.86, 46.02, 49.45, 53.55, 57.59, 60.27, 64.23, 65.91, 67.89, 71.93,
    74.29, 78.01, 81.95, 85.75, 89.43, 93.41, 97.13, 100.24, 104.76, 108.80, 112.26, 116.48,
];

fn clock(score: &Score, t: f32) -> f32 {
    let ps = &score.phrases;
    let (Some(first), Some(last)) = (ps.first(), ps.last()) else { return t };
    let start = |line| ps[ps.partition_point(|p| p.line < line)].from;
    let span = start(last.line) - first.from;
    if !(88.0..=148.0).contains(&span) {
        return t;
    }
    let end = ENTRIES.len() - 1;
    if last.line == end {
        let line = ps[ps.partition_point(|p| p.from <= t).saturating_sub(1)].line;
        if t < first.from || line == end {
            return ENTRIES[line] + t - start(line);
        }
        let from = start(line);
        return mix(ENTRIES[line], ENTRIES[line + 1], (t - from) / (start(line + 1) - from).max(0.001));
    }
    // Alternate transcriptions sometimes combine the two voices.
    mix(ENTRIES[0], ENTRIES[end], (t - first.from) / span)
}

fn rise(t: f32, from: f32, to: f32) -> f32 {
    smooth((t - from) / (to - from))
}

fn pulse(t: f32, centre: f32, width: f32) -> f32 {
    smooth(1.0 - (t - centre).abs() / width)
}

// Some replies begin in the middle of a line, sometimes even in a second
// phrase. Count the words from the line's first entrance, across those cuts.
fn bird_sings(score: &Score, j: usize) -> bool {
    let ps = &score.phrases;
    let line = ps[score.words[j].phrase].line;
    let first = ps[ps.partition_point(|p| p.line < line)].first;
    if ps.last().is_none_or(|p| p.line + 1 != ENTRIES.len()) {
        let t = clock(score, score.words[j].from);
        return (17.53..20.16).contains(&t) || (25.36..27.83).contains(&t) || (57.59..60.27).contains(&t) || (65.91..67.89).contains(&t);
    }
    let offset = j - first;
    match line {
        4 | 6 | 15 | 18 => true,
        1 | 3 | 12 | 14 | 24 => offset >= 3,
        2 => offset >= 6,
        5 => offset >= 7,
        8 | 17 => offset >= 2,
        _ => false,
    }
}

/// One envelope per word. The moving beak and the dial use the same
/// entrances as the text, even after a seek or a timing correction.
fn voices(score: &Score, t: f32) -> (f32, f32) {
    let Some((_, j)) = score.at(t) else { return (0., 0.) };
    let word = &score.words[j];
    let end = score.words.get(j + 1).map_or(word.to, |next| word.to.min(next.from));
    let span = (end - word.from).max(0.01);
    let sound = rise(t, word.from, word.from + span.min(0.21) * 0.45) * rise(t, end, end - span.min(0.32) * 0.5);
    if bird_sings(score, j) {
        (sound, 0.)
    } else {
        (0., sound)
    }
}

fn count_in(score: &Score, t: f32) -> [f32; 3] {
    let line = if t < 60. { 10 } else { 22 };
    let at = ENTRIES[line];
    let ps = &score.phrases;
    let start =
        ps.get(ps.partition_point(|p| p.line < line)).filter(|p| p.line == line && ps.last().is_some_and(|last| last.line + 1 == ENTRIES.len()));
    std::array::from_fn(|i| {
        let cue = start
            .and_then(|p| score.words.get(p.first + i))
            .filter(|w| ps[w.phrase].line == line)
            .map_or(at + i as f32 * 0.48, |w| clock(score, w.from));
        rise(t, cue, cue + 0.22)
    })
}

const INK: Color32 = Color32::from_rgb(12, 14, 31);
const GOLD: Color32 = Color32::from_rgb(255, 195, 79);
const CREAM: Color32 = Color32::from_rgb(255, 240, 191);
const RUST: Color32 = Color32::from_rgb(158, 54, 41);
const RED: Color32 = Color32::from_rgb(255, 79, 58);
const TEAL: Color32 = Color32::from_rgb(51, 166, 162);
const ICE: Color32 = Color32::from_rgb(149, 240, 223);

fn ink(hex: u32) -> Color32 {
    rgb(crate::party_scenes::hex(hex))
}

/// Each moving part has a pivot in its parent's coordinates. All the paper,
/// lettering and lighting go to the same canvas in the window and in exports.
struct Paper<'a> {
    out: &'a mut Canvas,
    mid: Pos2,
    u: f32,
    t: f32,
    chirp: f32,
    dial: f32,
    count: [f32; 3],
}

impl Paper<'_> {
    fn at(&self, v: Vec2) -> Pos2 {
        self.mid + self.u * v
    }

    fn local(&mut self, pivot: Vec2, scale: f32) -> Paper<'_> {
        Paper { mid: self.at(pivot), out: self.out, u: self.u * scale, ..*self }
    }

    fn shape<const N: usize>(&mut self, points: [Vec2; N], c: Color32) {
        self.out.fill(&points.map(|v| self.at(v)), c);
    }

    fn line<const N: usize>(&mut self, points: [Vec2; N], width: f32, c: Color32) {
        self.out.stroke(&points.map(|v| self.at(v)), false, width * self.u, c);
    }

    fn oval(&mut self, centre: Vec2, r: Vec2, c: Color32) {
        let n = if r.max_elem() * self.u < 12.0 { 12 } else { 40 };
        self.out.fill(&ellipse(self.at(centre), r * self.u, n), c);
    }

    fn dot(&mut self, centre: Vec2, r: f32, c: Color32) {
        self.oval(centre, Vec2::splat(r), c);
    }

    fn rim(&mut self, centre: Vec2, r: Vec2, width: f32, c: Color32) {
        self.out.stroke(&ellipse(self.at(centre), r * self.u, 48), true, self.u * width, c);
    }

    fn box_at(&mut self, centre: Vec2, size: Vec2, radius: f32, c: Color32) {
        self.out.fill(&rounded(self.at(centre), self.u * size, self.u * radius), c);
    }

    fn halo(&mut self, centre: Vec2, r: Vec2, c: Color32) {
        let (p, r) = (self.at(centre), r * self.u);
        self.out.haze(c, &|x| ellipse(p, r * (0.03 + x), 16));
    }

    fn wash(&mut self, centre: Vec2, size: Vec2, top: Color32, bottom: Color32) {
        let (p, r) = (self.at(centre), size * self.u);
        self.out.net(2, 2, &|x, y| (p + r * vec2(x - 0.5, y - 0.5), blend(top, bottom, y)));
    }
}

// A leaf turns halfway through a change of scene. The crease throws a
// moving shadow across the new page. The lyrics stay above the fold.
const TURNS: [f32; 10] = [17.53, 25.36, 32.65, 41.86, 57.59, 65.91, 74.29, 81.95, 97.13, 104.76];

pub(super) fn story(cx: &mut Cx) {
    let t = clock(cx.score, cx.t);
    let half = cx.half;
    const HALF_TURN: f32 = 0.59;
    let page = TURNS.partition_point(|&at| t >= at + HALF_TURN);
    let (chirp, dial) = voices(cx.score, cx.t);
    let count = if matches!(page, 2 | 3 | 6 | 7) { count_in(cx.score, t) } else { [0.; 3] };
    let mut scene = Paper { out: &mut cx.out, mid: cx.mid, u: cx.u, t, chirp, dial, count };
    scene.page(page, half);
    if let Some(&cut) = TURNS.get(page).filter(|&&at| t > at - HALF_TURN) {
        let fold = rise(t, cut - HALF_TURN, cut + HALF_TURN);
        let x = half.x * (1.0 - 2.0 * fold);
        let width = (0.25 * half.x).min(202.) * (PI * fold).sin();
        let edge = scene.at(vec2(x, 0.0));
        let mark = scene.out.mark();
        scene.page(page + 1, half);
        let slope = width * 0.52 / half.y;
        scene.out.keep(mark, &|p| p.x - edge.x + (p.y - edge.y) * slope);
        // The underside comes into view first at the lower corner. The
        // rounded crease catches the lamp, then shadows the page beneath.
        let at = |r: f32, v: f32| {
            let y = half.y * (2. * v - 1.);
            edge + vec2(width * r * (0.38 + v * 0.62) - y * slope, y) * cx.u
        };
        let paper = blend(ink(0xAB784B), ink(0x682837), rise(t, 26., 78.));
        scene.out.net(24, 4, &|u, v| {
            let lit = blend(INK, paper, (1. - (1. - u).powi(4)) * (0.66 + v * 0.34));
            let sheen = 0.41 * (0.4 + (v - 0.5).abs()) * (-((u - 0.7) / 0.23).powi(2)).exp();
            (at(u - 1., v), a(blend(lit, CREAM, sheen), 0.86 * smooth(u / 0.38)))
        });
        scene.out.net(13, 4, &|u, v| (at(u, v), a(INK, 0.67 * (1. - u).powi(2))));
        for r in [-0.16, -0.21] {
            scene.out.stroke(&[at(r, 0.), at(r, 1.)], false, width * 0.013 * cx.u, a(RUST, 0.68));
        }
    }
    // Light on dust motes and a soft vignette unify the cut edges of the sets.
    let dark = rise(t, 31.5, 65.0);
    for i in 0..44 {
        let x = 1.06 * (rnd(i, 61) * 2.0 - 1.0) + 0.052 * (t * 0.4 + i as f32).sin();
        let y = 2.1 * (rnd(i, 81) - t * (0.009 + 0.014 * rnd(i, 9))).rem_euclid(1.0) - 1.05;
        let strength = 0.32 + 0.26 * (t * 1.3 + i as f32).cos();
        scene.dot(half * vec2(x, y), 1.2 + 2.0 * rnd(i, 12), a(blend(CREAM, RED, dark), strength));
    }
    scene.out.net(17, 13, &|x, y| {
        let p = vec2(2.0 * x - 1.0, 2.0 * y - 1.0);
        (cx.mid + p * half * cx.u, a(INK, 0.64 * smooth((p.length_sq() - 0.86) / 1.1)))
    });
    if t < 2.1 && cx.score.at(cx.t).is_none() {
        cx.fade = rise(t, -0.15, 0.39) * rise(t, 2.1, 1.67);
        super::breaks::title(cx, super::breaks::name(cx.title), Vec2::ZERO, half.x * 1.15, 320.0);
    }
}

/// Two styles of paper lettering. The two speakers have different inks
/// even if both parts of their conversation share the same line.
pub(super) fn sing(cx: &mut Cx, phrase: usize) {
    let p = &cx.score.phrases[phrase];
    let now = cx.own(phrase, 0).start;
    let reply = p.kind == Kind::Hinge;
    let time = clock(cx.score, p.from);
    let late = time >= 57.5;
    let face = match (reply, late) {
        (false, false) => Face::Retro,
        (true, false) => Face::WideSlanted,
        (false, true) => Face::Serif,
        (true, true) => Face::Heavy,
    };
    let wide = (cx.half.x * mix(0.95, 1.63, rise(cx.half.y / cx.half.x, 0.99, 1.44))).min(1160.0);
    let chase = (57.43..105.).contains(&time);
    let high = (cx.half.y * if chase { 0.56 } else { 0.65 }).min(if p.n == 1 { 176.0 } else { 395.0 });
    let mut words = rock::laid(cx, phrase, face, false, [wide, high, 1.18, 0.0], None);
    let accent = if bird_sings(cx.score, now) {
        blend(rgb(cx.look.glow[0]), Color32::WHITE, 0.39)
    } else {
        blend(rgb(cx.look.sung), rgb(cx.look.mark), 0.86 * rise(clock(cx.score, cx.t), 39.0, 98.0))
    };
    // Let the outline and italic overhangs breathe without moving a row's centre.
    for row in words.chunk_by_mut(|a, b| a.at.y == b.at.y) {
        let centre = (row.len() - 1) as f32 * 0.5;
        for (i, w) in row.iter_mut().enumerate() {
            w.at.x += (i as f32 - centre) * 0.115 * w.size;
        }
        let w = &row[0];
        let at = cx.on(vec2(0.0, w.at.y));
        let r = vec2(w.at.x.abs() + 0.5 * w.size * w.text.width, w.size * 0.68) * cx.u;
        cx.out.haze(a(INK, 0.58 * cx.fade), &|x| ellipse(at, r * (0.86 + 0.93 * x), 24));
    }
    let enter = rise(cx.t - p.from, 0.0, 0.26);
    for w in words {
        let sung = w.j == now;
        let word = &cx.score.words[w.j];
        let lift = if sung { pulse(cx.t - word.from, 0.13, 0.13) } else { 0.0 };
        let at = w.at + vec2(0.0, w.size * (0.10 * (1.0 - enter) - 0.038 * lift));
        let scale = if reply { mix(0.76, 1.0, enter) } else { 1.0 };
        let skew = if reply { 0.0 } else { 0.10 * (1.0 - enter) };
        let size = w.size;
        let place = move |v: Vec2| Some(at + vec2(v.x + v.y * skew, v.y * scale) * size);
        let colour = if sung {
            accent
        } else if w.j < now {
            rgb(cx.look.past)
        } else {
            blend(rgb(cx.look.next), INK, 0.12)
        };
        let px = size * cx.u;
        let shade = a(INK, 0.94 * cx.fade);
        let (mid, u) = (cx.mid, cx.u);
        let edge = |v| place(v).map(|p| mid + (p + vec2(0.0, 0.028 * size)) * u);
        cx.out.outline(&w.text, px, shade, (0.056 * px).clamp(1.0, 5.0), 1.0, &edge);
        if sung {
            let run = ((cx.t - word.from) / (word.to - word.from).max(0.06)).clamp(0.0, 1.0);
            let tip = cx.on(at + vec2((run - 0.5) * w.text.width, w.text.reach()[1] + 0.092) * size);
            let radius = 0.055 * px;
            cx.out.haze(a(accent, 0.8 * cx.fade), &|x| ellipse(tip, vec2(5.4, 3.1) * radius * x, 12));
            cx.out.fill(&[tip - vec2(radius, 0.0), tip - vec2(0.0, radius), tip + vec2(radius, 0.0), tip + vec2(0.0, radius)], a(CREAM, cx.fade));
        }
        let set = Set { own: cx.fixed(w.j), ..Set::plain(&word.text, face) };
        cx.stamp(&set, Stand { size, way: Box::new(place), colour, alpha: 0.8 + 0.2 * enter }, 1.0, Blur::None);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::staging;
    use super::*;
    use crate::lyric_source::{Line, Lyrics};
    use crate::party_styles::score;

    const TITLE: &str = "It's me, It's Verity";
    const ARTIST: &str = "Horror Skunx";

    fn lyrics() -> Lyrics {
        let lines = ENTRIES
            .iter()
            .enumerate()
            .map(|(i, time)| {
                let at = 1.4 + 1.08 * time;
                let text = if i == 2 { "All the little folded wings are ready to take flight" } else { "Open the window" };
                let words = if i == 10 || i == 22 { vec![(at, at + 0.18), (at + 0.76, at + 1.), (at + 1.48, at + 1.8)] } else { Vec::new() };
                Line { at, text: text.into(), words }
            })
            .collect();
        Lyrics { lines, source: "test".into(), placed: true }
    }

    #[test]
    fn verity_tracks_both_speakers_and_the_count_across_phrase_breaks() {
        let lyrics = lyrics();
        let mut s = score(&lyrics, &Kind::turns(""), 57);
        let original = s.words.clone();
        let show = staging("It’s Me, It’s Verity - Single", ARTIST, Some(&lyrics), "").unwrap();
        crate::party_shows::stage(&mut s, &lyrics, show);
        assert_eq!(s.words, original);
        assert_eq!(s.backdrop, Some(Backdrop::Verity));
        assert!(s.phrases.iter().all(|p| matches!(p.kind, Kind::Vinyl | Kind::Hinge)));
        assert!(s.phrases.len() > ENTRIES.len());
        let first = |line| s.phrases.iter().find(|p| p.line == line).unwrap().first;
        for line in (0..ENTRIES.len()).rev() {
            let t = s.words[first(line)].from;
            assert!((clock(&s, t) - ENTRIES[line]).abs() < 0.001);
            assert!(clock(&s, t - 0.01) < clock(&s, t));
        }
        let j = first(2);
        assert_ne!(s.words[j].phrase, s.words[j + 6].phrase);
        let middle = |k: usize| (s.words[k].from + s.words[k + 1].from) * 0.5;
        assert_eq!(voices(&s, middle(j)), (0., 1.));
        assert_eq!(voices(&s, middle(j + 6)), (1., 0.));
        assert_eq!(voices(&s, 0.), (0., 0.));
        for n in [22, 10] {
            for i in [2, 0, 1] {
                let t = clock(&s, s.words[first(n) + i].from + 0.32);
                assert_eq!(count_in(&s, t), std::array::from_fn(|k| if k <= i { 1. } else { 0. }));
            }
        }
        assert!(staging(TITLE, ARTIST, None, "Vinyl").is_none());
        assert!(crate::party_shows::of(TITLE, "Another band").is_none());
    }

    #[test]
    fn verity_handles_combined_lines_fragments_and_instrumentals() {
        let mut lyrics = lyrics();
        lyrics.lines.remove(4);
        let s = score(&lyrics, &Kind::turns(""), 0);
        let mid = (s.phrases[0].from + s.phrases.last().unwrap().from) / 2.;
        assert!((clock(&s, mid) - (ENTRIES[0] + ENTRIES[32]) / 2.).abs() < 0.001);
        lyrics.lines.truncate(3);
        let s = score(&lyrics, &Kind::turns(""), 0);
        for t in TURNS {
            assert_eq!(clock(&s, t), t);
            assert_eq!(clock(&Score::default(), t), t);
        }
        assert_eq!(count_in(&s, 78.35), [1., 0., 0.]);
    }

    #[test]
    fn verity_seeks_return_to_the_same_picture_in_both_orientations() {
        let _look = crate::holo_theme::look_for_pictures();
        let show = staging(TITLE, ARTIST, None, "").unwrap();
        let s = Score { backdrop: show.backdrop, ..Score::default() };
        let look = show.look.unwrap();
        for size in [vec2(288., 162.), vec2(162., 288.)] {
            let mut snap = crate::ui_snapshot::Snapshot::new(size);
            let mut frame = |t| {
                let scene = Scene { score: &s, look: &look, t, kick: 0., bands: &[], acts: true, title: TITLE, artist: ARTIST, status: "" };
                let image = snap.render(2, |ctx| {
                    let p = ctx.layer_painter(eframe::egui::LayerId::background());
                    paint(&p, Rect::from_min_size(Pos2::ZERO, size), &scene, || {});
                });
                (0..image.width * image.height).map(|i| image.pixel(i % image.width, i / image.width)).collect::<Vec<_>>()
            };
            let count = frame(38.85);
            for t in [1.1, 17.53, 23., 28.6, 51., 59., 72., 79., 91., 102., 116., 121.] {
                let image = frame(t);
                assert!(image.iter().flatten().filter(|&&c| c > 160).count() > 30, "dark at {t}");
                assert!(image != count, "stuck at {t}");
            }
            assert!(count == frame(38.85));
        }
    }
}
