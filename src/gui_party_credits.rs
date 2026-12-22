//! What I've Done (Linkin Park): a film's end credits between black bars. Verses are title cards in
//! wide-tracked capitals, the chorus cuts to the credits: a bold main title, then a role and a
//! name beside each other. Behind them slate smoke, 35mm grain and the bars; nothing moves with the beat.

use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;

/// The roles a chorus line is credited with, in turn (invented, no real names).
const ROLES: [&str; 8] = ["DIRECTED BY", "WRITTEN BY", "PRODUCED BY", "MUSIC BY", "IN MEMORY OF", "EDITED BY", "WITH SPECIAL THANKS", "STARRING"];

/// A word set in capitals with `track` ems of space between its letters.
fn tracked(face: Face, word: &str, track: f32) -> Text {
    let t = text(face, &word.to_uppercase());
    let mid = (t.letters.len() as f32 - 1.0) / 2.0;
    Text { width: t.width + track * (t.letters.len() as f32 - 1.0).max(0.0), letters: t.letters.iter().enumerate().map(|(i, (s, at))| (s.clone(), *at + vec2(track * (i as f32 - mid), 0.0))).collect() }
}

/// A phrase's words set in rows: where each stands (its middle), and how large the type is.
struct Laid {
    size: f32,
    rows: usize,
    words: Vec<(usize, Vec2, Text)>,
}

/// The words of `phrase` in as few rows (up to four) as keep the type at least `min`; at most `max`
/// and no wider than `limit`; `align` 0, 0.5, 1: `at` is their left end, middle, right end.
fn lay(cx: &Cx, phrase: usize, face: Face, track: f32, [max, min, limit]: [f32; 3], at: Vec2, align: f32) -> Laid {
    let p = &cx.score.phrases[phrase];
    let all: Vec<(usize, Text)> = (p.first..p.first + p.n).map(|j| (j, tracked(face, &cx.score.words[j].text, track))).collect();
    let gap = 0.3 + track;
    let em = |r: &[(usize, Text)]| (r.iter().map(|(_, t)| t.width).sum::<f32>() + gap * r.len().saturating_sub(1) as f32).max(0.1);
    // (The least width that fits the words in `n` rows, filling each row in turn.)
    let split = |n: usize| {
        let (mut lo, mut hi) = (0.1f32, em(&all));
        for _ in 0..24 {
            let w = (lo + hi) / 2.0;
            let (mut rows, mut from) = (1, 0);
            for k in 1..=all.len() {
                if k - from > 1 && em(&all[from..k]) > w {
                    rows += 1;
                    from = k - 1;
                }
            }
            if rows <= n { hi = w } else { lo = w }
        }
        hi
    };
    let h = picture(cx.half);
    let (mut n, mut size) = (1, 0.0);
    while n <= 4.min(all.len().max(1)) {
        size = max.min(limit / split(n)).min(1.7 * h / (1.35 * n as f32));
        if size >= min { break }
        n += 1;
    }
    let n = n.min(4.min(all.len().max(1)));
    let w = split(n);
    let (mut cuts, mut from) = (Vec::new(), 0);
    for k in 1..=all.len() {
        if k - from > 1 && em(&all[from..k]) > w {
            cuts.push(k - 1 - from);
            from = k - 1;
        }
    }
    let (mut rest, mut rows) = (all, Vec::new());
    for c in cuts {
        let tail = rest.split_off(c);
        rows.push(std::mem::replace(&mut rest, tail));
    }
    rows.push(rest);
    let count = rows.len();
    let mut words = Vec::new();
    for (r, row) in rows.into_iter().enumerate() {
        let (w, y) = (em(&row), at.y + (r as f32 - (count as f32 - 1.0) / 2.0) * 1.35 * size);
        let mut x = at.x - align * w * size;
        for (j, t) in row {
            let wd = t.width;
            words.push((j, vec2(x + wd * size / 2.0, y), t));
            x += (wd + gap) * size;
        }
    }
    Laid { size, rows: count, words }
}

/// A word's colour now: slate before it is sung, cool white as it is, silver after.
fn tone(cx: &Cx, j: usize) -> Color32 {
    let w = &cx.score.words[j];
    let (sung, past, next) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.next));
    holo::mix(holo::mix(next, sung, smooth((cx.t - w.from) / 0.12)), past, smooth((cx.t - w.to) / 1.6))
}

fn draw(cx: &mut Cx, laid: &Laid, alpha: f32) {
    let (mid, u, size) = (cx.mid, cx.u, laid.size);
    for (j, c, t) in &laid.words {
        let colour = holo::a(tone(cx, *j), alpha * cx.fade);
        cx.out.word(t, size * u, colour, Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (*c + v * size) * u));
    }
}

/// A small role line whose middle stands at `c`.
fn lead(cx: &mut Cx, role: &str, c: Vec2, size: f32, alpha: f32) {
    let (mid, u, t) = (cx.mid, cx.u, tracked(Face::Wide, role, 0.4));
    let colour = holo::a(rgb(cx.look.mark), alpha * cx.fade);
    cx.out.word(&t, size * u, colour, Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (c + v * size) * u));
}

/// A hairline that fades out at both ends.
fn rule(cx: &mut Cx, y: f32, half: f32, colour: Color32) {
    let (mid, u) = (cx.mid, cx.u);
    let w = cx.out.pixel() / u;
    cx.out.net(3, 2, &|x, v| (mid + vec2((x * 2.0 - 1.0) * half, y + (v - 0.5) * 2.0 * w) * u, holo::a(colour, 1.0 - (x * 2.0 - 1.0).abs())));
}

/// A verse is a title card; a chorus line is a credit: the first of them the film's main title.
pub(super) fn credits(cx: &mut Cx, phrase: usize) {
    let (score, t, half) = (cx.score, cx.t, cx.half);
    let p = &score.phrases[phrase];
    let (since, h, limit) = (t - p.from, picture(half), half.x * 1.72);
    if !p.chorus {
        // (Wide-tracked capitals, in at a crisp fade; the tracking opens a little as the line is read.)
        let track = 0.2 + 0.03 * since.clamp(0.0, 8.0) / 8.0;
        let laid = lay(cx, phrase, Face::Bold, track, [h * 0.3, h * 0.2, limit], vec2(0.0, 0.0), 0.5);
        return draw(cx, &laid, smooth((since + 0.2) / 0.35));
    }
    let start = (0..=phrase).rev().find(|i| *i == 0 || !score.phrases[i - 1].chorus).unwrap_or(0);
    let cut = smooth((since + 0.04) / 0.12);
    let (k, run) = (phrase - start, (1..=start).filter(|i| score.phrases[*i].chorus && !score.phrases[i - 1].chorus).count());
    let laid = if k == 0 {
        // (The main title, between two hairlines that open from the middle.)
        let laid = lay(cx, phrase, Face::Bold, 0.08, [h * 0.5, h * 0.3, limit], vec2(0.0, 0.0), 0.5);
        let (reach, high) = (half.x * 0.8 * smooth(since / 0.9), laid.rows as f32 * 1.35 * laid.size / 2.0 + 40.0);
        let ink = holo::a(rgb(cx.look.mark), 0.5 * cut);
        rule(cx, -high, reach, ink);
        rule(cx, high, reach, ink);
        // (An anamorphic flare across the title: a thin bright core in a wide faint falloff, easing in with it and out as the next credit comes.)
        let env = smooth(since / 1.6) * (1.0 - smooth((t - p.until + 0.2) / 0.5)) * cx.fade;
        if env > 0.01 {
            // (It stands in the gap below the first row, never through a word.)
            let (mid, u, [_, _, white]) = (cx.mid, cx.u, cx.look.glow.map(rgb));
            let at = mid + vec2(0.0, laid.words[0].1.y + 0.68 * laid.size) * u;
            cx.out.haze(holo::a(white, 0.07 * env), &|x| ellipse(at, vec2(half.x * 0.95, 0.12 * h) * u * (0.4 + 0.7 * x), 28));
            cx.out.haze(holo::a(holo::mix(white, Color32::from_rgb(0xA8, 0xD0, 0xFF), 0.5), 0.9 * env), &|x| ellipse(at, vec2(half.x * 0.9, 2.2) * u * (0.4 + 0.7 * x), 28));
        }
        laid
    } else {
        // (A credit: its small-caps role on a line of its own above the lyric.)
        let role = ROLES[(run * 3 + k) % ROLES.len()];
        // (Every credit stands in one fixed column at the left, so the blocks line up.)
        let (left, column) = (-0.85 * half.x, 1.7 * half.x);
        let laid = lay(cx, phrase, Face::Wide, 0.04, [h * 0.3, h * 0.24, column], vec2(left, 0.0), 0.0);
        let rw = tracked(Face::Wide, role, 0.4).width;
        let small = (h * 0.1).min(column / rw);
        lead(cx, role, vec2(left + 0.5 * rw * small, -(laid.rows as f32) * 1.35 * laid.size / 2.0 - 0.5 * small - 0.25 * laid.size), small, smooth((since + 0.1) / 0.25));
        laid
    };
    draw(cx, &laid, cut);
}

/// A cinema: slate smoke drifting slowly in the picture, 35mm grain over it, a vignette, and the
/// solid black bars of the 2.39:1 frame, which also carry the song's title while nothing is sung.
pub(super) fn cinema(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let h = picture(half);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let (ground, depth, [smoke, _, white]) = (rgb(cx.look.ground), rgb(cx.look.depth), cx.look.glow.map(rgb));
    cx.ground(ground);
    // (The light of the picture breathes by the clock, a breath of it.)
    let breath = 1.0 + 0.12 * (t * 0.3).sin();
    cx.out.net(2, 3, &|x, y| (on((x * 2.0 - 1.0) * half.x, (y * 2.0 - 1.0) * h), holo::a(depth, 0.3 * breath * (1.0 - 0.8 * (y * 2.0 - 1.0).powi(2)))));
    // (Three long banks of smoke, each crossing slowly: no blob is ever small or quick.)
    for k in 0..3 {
        let f = k as f32 * 2.1;
        let c = on(0.5 * half.x * (0.04 * t + f).sin(), h * 0.45 * (0.027 * t + f * 1.3).sin());
        let r = vec2(half.x * (0.75 + 0.1 * k as f32), h * (0.3 + 0.06 * k as f32)) * u;
        cx.out.haze(holo::a(smoke, 0.1 * breath), &|x| ellipse(c, r * (0.4 + 0.7 * x), 36));
    }
    // (The picture a breath lighter than the bars.)
    cx.out.fill(&[on(-half.x, -h), on(half.x, -h), on(half.x, h), on(-half.x, h)], holo::a(smoke, 0.035));
    // (Darker towards the sides.)
    for s in [-1.0f32, 1.0] {
        cx.out.net(2, 2, &|x, y| (on(s * half.x * (1.0 - 0.6 * x), (y * 2.0 - 1.0) * h), holo::a(ground, 0.7 * (1.0 - x))));
    }
    // (Fine grain, new at film's twenty-four frames a second: dense, a pixel across, very faint.)
    let frame = (t * 24.0).max(0.0) as usize;
    let px = cx.out.pixel() / u;
    for k in 0..900 {
        let a = frame * 1009 + k;
        let (x, y) = ((rnd(a, 71) * 2.0 - 1.0) * half.x, (rnd(a, 72) * 2.0 - 1.0) * h);
        let s = px * (0.4 + 0.4 * rnd(a, 73));
        cx.out.fill(&[on(x - s, y - s), on(x + s, y - s), on(x + s, y + s), on(x - s, y + s)], holo::a(Color32::WHITE, 0.012 + 0.02 * rnd(a, 74)));
    }
    scenery::paint(cx, crate::party_scenes::Scenery::Film, [white, smoke], 0.65);
    // (The bars, solid.)
    let bar = |y0: f32, y1: f32| [on(-half.x - 4.0, y0), on(half.x + 4.0, y0), on(half.x + 4.0, y1), on(-half.x - 4.0, y1)];
    cx.out.fill(&bar(-half.y - 4.0, -h), Color32::BLACK);
    cx.out.fill(&bar(h, half.y + 4.0), Color32::BLACK);
    // (A hairline where the picture meets each bar, so the edge reads crisp.)
    for y in [-h, h] {
        cx.out.stroke(&[on(-half.x, y), on(half.x, y)], false, cx.out.pixel(), holo::a(white, 0.16));
    }
    // (While nothing is sung, the title stands between the bars.)
    let shown = match cx.score.part(t) {
        Part::Intro { left } => smooth(t / 1.2) * smooth(left / 0.8),
        Part::Break { long, into } if long >= 6.0 => smooth(into / 1.0) * smooth((long - into) / 0.8),
        Part::Outro { since } => smooth(since / 1.2),
        _ => 0.0,
    };
    if shown > 0.01 && cx.score.at(t).is_none() {
        let tt = tracked(Face::Light, cx.title, 0.3);
        let size = (h * 0.26).min(half.x * 1.7 / tt.width.max(0.1));
        let colour = holo::a(rgb(cx.look.sung), 0.9 * shown);
        cx.out.word(&tt, size * u, colour, Blur::None, &|_, _| Some(STILL), &|v| Some(on(0.0, 0.0) + v * size * u));
        let reach = half.x * 0.5 * smooth(shown);
        rule(cx, size * 0.9, reach, holo::a(white, 0.4 * shown));
    }
}
