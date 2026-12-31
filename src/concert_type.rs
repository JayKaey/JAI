//! The words are set once as a centred block. The sung word takes a detail
//! from the set. Keep the line's measure when switching to hand lettering.

use super::*;

fn face(set: Concert) -> Face {
    match set {
        Marionette | Express => Face::Narrow,
        Cinders => Face::Retro,
        MusicTv => Face::Heavy,
        Strike | Spectrum => Face::HeavySlanted,
        Voltage => Face::Sign,
        Chalk => Face::Marker,
        Cabaret => Face::Brush,
        Scanner => Face::Wide,
        Chrome => Face::WideSlanted,
        Brimstone => Face::Serif,
        Weightless => Face::Plain,
        Sawblade => Face::HeavySlanted,
        Padded | Leather | Gambit => Face::Heavy,
        Headlight => Face::WideSlanted,
        Hound => Face::Retro,
        Stitches | Tarot | Megalith | Quest | Ballroom => Face::Serif,
        Katana => Face::Brush,
        Tavern => Face::Sign,
        Chainsaw => Face::Narrow,
    }
}

fn capitals(set: Concert) -> bool {
    !matches!(set, Cinders | Cabaret | Katana)
}

/// Across an instrumental the artist sits under the title, and the way to the next words under
/// both: its height is what this gives back. In a told song all three rise to the top and leave
/// the stage to its hero. Give a real sleeve the whole space, since it already carries its own
/// lettering.
/// A song's title between its lines: its words, how wide and how high it may be, where its middle
/// stands, and its rows (which of the words, how large, how high).
#[allow(clippy::type_complexity)]
fn title(cx: &Cx, set: Concert) -> (String, [f32; 3], Vec<(std::ops::Range<usize>, f32, f32)>) {
    let up = lifted(cx, set);
    let title = breaks::name(cx.title);
    let title = if capitals(set) { title.to_uppercase() } else { title.to_owned() };
    let words: Vec<_> = title.split_whitespace().collect();
    let wide = measure(cx);
    let high = if set == MusicTv { (1.22 * cx.half.y).min(615.) } else { (0.76 * cx.half.y).min(386.) } * (1. - 0.5 * up);
    let wide = wide * (1. - 0.4 * up);
    // (The words' part of the screen is about half of it. A lamp, a shelf or the board keeps its place.)
    let roof = if matches!(set, Padded | Tavern | Gambit | Ballroom) { 1. } else { 1.8 };
    let top = mix(-0.15 * cx.half.y, 0.5 * high - roof * cx.half.y, up);
    let rows = if set == MusicTv && words.len() > 1 {
        let cut = words.len() - 1;
        vec![(0..cut, high * 0.43, -high * 0.39), (cut..cut + 1, high * 0.45, high * 0.15)]
    } else {
        block(face(set), &words, wide, high, 1.14)
    };
    (title, [wide, high, top], rows)
}

pub(in super::super) fn heading(cx: &mut Cx, s: &Scene, set: Concert) -> f32 {
    let (dots, up) = (cx.half.y * if set == MusicTv { 0.89 } else { 0.55 }, lifted(cx, set));
    if s.album.is_some() {
        return dots;
    }
    let (title, [wide, high, top], rows) = title(cx, set);
    let words: Vec<_> = title.split_whitespace().collect();
    for (row, size, y) in rows {
        let marker = set == MusicTv && row.end == words.len();
        let name = words[row].join(" ");
        let base = if marker { Face::Marker } else { face(set) };
        let size = size.min(wide / text(base, &name).width.max(0.1));
        let at = v(0., y + top);
        let colour = if marker { rgb(cx.look.mark) } else { rgb(cx.look.sung) };
        print(cx, set, &name, base, at, size, colour, None);
    }
    let artist = s.artist.to_uppercase();
    let size = (53. - 15. * up).min(wide / text(Face::Wide, &artist).width.max(0.1));
    let under = top + 0.5 * high + 34.;
    let at = v(0., mix(cx.half.y * if set == MusicTv { 0.55 } else { 0.34 }, under, up));
    let colour = if cx.bright() { WHITE } else { rgb(cx.look.past) };
    let mut art = Art { out: &mut cx.out, mid: cx.mid, u: cx.u, t: cx.t, cues: Cues::default() };
    art.label(Face::Wide, &artist, at + v(0., 4.), size, a(BLACK, cx.fade));
    art.label(Face::Wide, &artist, at, size, a(colour, cx.fade));
    hop(cx, set);
    mix(dots, under + 58., up)
}

fn measure(cx: &Cx) -> f32 {
    (cx.half.x * 1.58).min(2060.)
}

/// Where each word of a phrase stands, and how large.
fn placed(cx: &Cx, phrase: usize, set: Concert) -> Vec<rock::Laid> {
    let high = (cx.half.y * 1.39).min(if cx.score.phrases[phrase].n == 1 { 282. } else { 650. });
    let lead = if matches!(set, Chalk | MusicTv | Cabaret | Cinders | Ballroom) { 1.38 } else { 1.21 };
    let wide = measure(cx);
    let mut words = rock::laid(cx, phrase, face(set), capitals(set), [wide, high, lead, 0.], None);
    // Reserve room once for the widest pose. Neighbouring words never
    // have to move along the line when a held syllable opens out.
    let advance = |w: &rock::Laid| {
        let timed = &cx.score.words[w.j];
        let held = if cx.acts && timed.to - timed.from > 0.85 { 0.45 } else { 0. };
        let again = if cx.acts { 0.05 * timed.again.min(4) as f32 } else { 0. };
        w.text.width * (1. + again) + held + if set == MusicTv { 0.44 } else { 0.32 }
    };
    for row in words.chunk_by_mut(|a, b| a.at.y == b.at.y).filter(|row| row.len() > 1) {
        let total: f32 = row.iter().map(advance).sum();
        let size = row[0].size.min(wide / total);
        let mut x = -total * 0.5;
        for w in row {
            let step = advance(w);
            w.at.x = (x + step * 0.5) * size;
            w.size = size;
            x += step;
        }
    }
    words
}

/// The ball of "Big Balls", which hops from word to word as they are sung, and over the title while
/// nobody sings.
pub(in super::super) fn hop(cx: &mut Cx, set: Concert) {
    if set != Ballroom {
        return;
    }
    let phrases = &cx.score.phrases;
    let next = phrases.partition_point(|p| p.from <= cx.t);
    // (On top of the word as it stands just now: held it opens, and sung again it leans and grows.)
    let land = |w: &rock::Laid| {
        let carried = acts::Carried::by(cx.doing(cx.fixed(w.j), &w.text, WHITE, &|p| Some(w.at + p * w.size)), &w.text);
        ball::Stand { from: cx.score.words[w.j].from, at: w.at + carried.at(v(0., -w.text.reach()[0]), acts::To::Word).0 * w.size, size: w.size }
    };
    let mut stands: Vec<_> = next.checked_sub(1).map_or(Vec::new(), |p| placed(cx, p, set).iter().map(land).collect());
    let (from, to) = (next.checked_sub(1).map_or(0., |p| phrases[p].until), phrases.get(next).map_or(f32::MAX, |p| p.from));
    if to - from >= breaks::PAUSE {
        let (title, [wide, _, top], rows) = title(cx, set);
        let (words, mut spots) = (title.split_whitespace().collect::<Vec<_>>(), Vec::new());
        for (row, size, y) in rows {
            let whole = text(face(set), &words[row.clone()].join(" "));
            let (size, parts) = (size.min(wide / whole.width.max(0.1)), words[row].iter().map(|w| text(face(set), w)).collect::<Vec<_>>());
            let gap = (whole.width - parts.iter().map(|p| p.width).sum::<f32>()) / (parts.len() - 1).max(1) as f32;
            let mut x = -0.5 * whole.width;
            for part in parts {
                spots.push((v((x + 0.5 * part.width) * size, y + top - part.reach()[0] * size), size));
                x += part.width + gap;
            }
        }
        const HOP: f32 = 0.92;
        let first = from + 0.6;
        let k = ((cx.t - first) / HOP).floor().max(0.) as usize;
        stands.extend((k..k + 2).map(|k| (first + HOP * k as f32, spots[k % spots.len()])).filter(|(at, _)| *at < to - 0.45).map(|(from, (at, size))| ball::Stand { from, at, size }));
    }
    if next < phrases.len() {
        stands.extend(placed(cx, next, set).first().map(land));
    }
    ball::hop(cx, &stands);
}

pub(in super::super) fn sing(cx: &mut Cx, phrase: usize, set: Concert) {
    let (p, now) = (&cx.score.phrases[phrase], cx.own(phrase, 0).start);
    let upper = capitals(set);
    let enter = 1. - smooth((cx.t - p.from) / 0.25);
    for w in placed(cx, phrase, set) {
        let word = &cx.score.words[w.j].text;
        let name = if upper { word.to_uppercase() } else { word.clone() };
        let hot = now == w.j;
        let mut colour = rgb(if hot { cx.look.sung } else if w.j < now { cx.look.past } else { cx.look.next });
        let (mut base, mut size, mut at) = (face(set), w.size, w.at);
        if set == MusicTv && hot {
            base = Face::Marker;
            size *= (w.text.width / text(base, &name).width.max(0.1)).min(1.13);
            colour = rgb(if w.j % 2 == 0 { cx.look.mark } else { cx.look.sung });
        }
        let side = if w.j % 2 == 0 { 1. } else { -1. };
        let motion = match set {
            Express | Chrome => v(-0.49 * enter, 0.),
            Marionette => v(0., -0.26 * enter),
            Weightless => v(0., 0.047 * (1.3 * cx.t + w.j as f32 * 0.83).sin()),
            // (It gives way under the ball that lands on it.)
            Ballroom => {
                let since = (cx.t - cx.score.words[w.j].from).max(0.);
                v(0., 0.085 * enter * side + 0.13 * (22. * since).sin() * (-7. * since).exp())
            }
            Strike | Voltage => v(0.08 * enter * side, 0.),
            _ => v(0., 0.085 * enter * side),
        };
        at += motion * size;
        print(cx, set, &name, base, at, size, colour, Some((w.j, hot)));
    }
    hop(cx, set);
}

#[allow(clippy::too_many_arguments)]
fn print(cx: &mut Cx, set: Concert, name: &str, face: Face, at: Vec2, size: f32, mut colour: Color32, word: Option<(usize, bool)>) {
    if set.told() {
        return words::print(cx, set, name, face, at, size, word);
    }
    let (mid, u, t, fade) = (cx.mid, cx.u, cx.t, cx.fade);
    let (j, hot) = word.unwrap_or((0, true));
    let towards = word.map_or(1., |(i, _)| {
        let w = &cx.score.words[i];
        ((t - w.from) / (w.to - w.from).max(0.06)).clamp(0., 1.)
    });
    let paper = cx.bright() && cx.score.backdrop.is_none();
    if cx.bright() && !paper {
        colour = blend(colour, WHITE, 0.34);
    }
    let letters = text(face, name);
    let (px, span) = (size * u, letters.width);
    let turn = match set {
        MusicTv if face == Face::Marker => -0.087,
        MusicTv => 0.038,
        Chalk => 0.042 * (j as f32 * 7.3).cos(),
        Express | Chrome => -0.033,
        _ => 0.,
    };
    let skew = match set { Voltage => 0.18, Express => 0.22, _ => 0. };
    let rot = Rot2::from_angle(turn);
    let place = move |q: Vec2| Some(at + rot * v(q.x - q.y * skew, q.y) * size);
    // (What is drawn about the letters goes along with them.)
    let own = word.and_then(|(i, _)| cx.fixed(i));
    let carried = acts::Carried::by(cx.doing(own, &letters, colour, &place), &letters);
    let project = |q| place(carried.at(q, acts::To::Letters).0).map(|p| mid + p * u);
    let shadow = if paper { WHITE } else { ink(0x080412) };
    let accent = rgb(cx.look.mark);
    let half = span * 0.5;
    let [up, down] = letters.reach();
    let tip = v((towards - 0.5) * span, down + 0.084);

    // Low light behind the active word stays inside the line's leading.
    if hot && !paper {
        let light = match set { Strike => ink(0x2373FF), Cabaret => accent, Brimstone => ink(0xFF1202), _ => colour };
        let glow = if matches!(set, Strike | Cabaret | Brimstone) { 0.44 } else { 0.18 };
        cx.out.haze(a(light, fade * glow), &|x| ellipse(mid + at * u, v(half + 0.5, 0.78) * px * (0.22 + x), 22));
    }
    let line = |cx: &mut Cx, points: &[Vec2], width: f32, c: Color32| {
        let pts: Vec<_> = points.iter().filter_map(|&p| project(p)).collect();
        cx.out.stroke(&pts, false, width * px, a(c, fade));
    };
    if hot && word.is_some() {
        match set {
            Marionette => for side in [-1., 1.] {
                let x = half * side * 0.81;
                let top = v(x + side * 0.54 + 0.06 * (t * 2.).sin(), -4.5 * cx.half.y / size);
                // (The hand that holds the string stays where it is.)
                let ends: Vec<_> = [place(top).map(|p| mid + p * u), project(v(x, -up))].into_iter().flatten().collect();
                cx.out.stroke(&ends, false, 0.009 * px, a(colour, 0.72 * fade));
                cx.out.fill(&circle(project(v(x, -up)).unwrap(), px * 0.028), a(colour, fade));
            },
            Scanner => {
                for sx in [-1., 1.] {
                    for sy in [-1., 1.] {
                        let corner = v(sx * (half + 0.065), if sy > 0. { down + 0.07 } else { -up - 0.07 });
                        line(cx, &[corner - v(sx * 0.11, 0.), corner, corner - v(0., sy * 0.11)], 0.021, colour);
                    }
                }
                line(cx, &[v(tip.x, -up - 0.11), tip], 0.013, accent);
            }
            Strike | Voltage => {
                let start = v(-half, tip.y);
                let mut arc = storm::jag(start, tip, 17, 0.062, j);
                if set == Voltage {
                    arc = vec![start, v(tip.x - 0.24, tip.y), v(tip.x - 0.1, tip.y - 0.08), v(tip.x - 0.18, tip.y + 0.052), tip];
                }
                line(cx, &arc, 0.051, a(accent, 0.43));
                line(cx, &arc, 0.016, colour);
            }
            Spectrum | Chrome => {
                let start = v(-half, tip.y);
                line(cx, &[start, tip], 0.037, a(accent, 0.85));
                line(cx, &[start, tip], 0.013, WHITE);
            }
            Chalk | MusicTv => {
                let l = v(-half - 0.04, tip.y);
                line(cx, &[l, tip - v(0., 0.02), tip - v(span * 0.4 * towards, -0.035)], 0.029, colour);
                line(cx, &[l + v(0.05, 0.052), tip + v(0., 0.015)], 0.009, a(colour, 0.72));
            }
            Express => for n in 0..3 {
                let end = v(-half, -0.3 + n as f32 * 0.29);
                line(cx, &[end - v(0.3 + 0.24 * n as f32, 0.), end], 0.013, a(colour, 0.67));
            },
            Cinders | Brimstone => for i in 0..13 {
                let f = (t * 0.87 + rnd(i, 19)).fract();
                let p = v((rnd(i, 7) - 0.5) * span + 0.045 * (f * TAU).sin(), -up + 0.13 - f * 0.64);
                line(cx, &[p, p + v(-0.008, 0.033)], 0.012, a(colour, (PI * f).sin()));
            },
            _ => {}
        }
    }
    if !paper && matches!(set, Spectrum | Chrome | Strike | Marionette) {
        let c = mid + at * u;
        let extent = cx.half.x * u;
        cx.out.tint = Some(Box::new(move |p| {
            let y = ((p.y - c.y) / px + 0.5).clamp(0., 1.);
            if set == Spectrum {
                let rainbow = space::spectrum(0.5 + 0.59 * (p.x - mid.x) / extent + 0.047 * (t * 0.45).sin());
                blend(rainbow, WHITE, if hot { 0.53 } else { 0.12 })
            } else if set == Chrome {
                let silver = if y < 0.51 { blend(ink(0x94C8F6), WHITE, 2. * y) } else { blend(ink(0x866587), ink(0xFFF9DA), 2. * y - 1.) };
                blend(silver, colour, if hot { 0.63 } else { 0.18 })
            } else {
                blend(colour, if y < 0.5 { WHITE } else { accent }, (y - 0.5).abs() * 0.85)
            }
        }));
    }
    if set == Cabaret && !paper {
        colour = blend(colour, WHITE, if hot { 0.62 } else { 0.16 });
    }
    let stand = Stand { size, way: Box::new(place), colour, alpha: 1. };
    let tint = cx.out.tint.take();
    cx.stamp_with(&Set { own, ..Set::plain(name, face) }, stand, 1., Blur::None, |out, each, on| {
        if matches!(set, MusicTv | Chrome | Express | Voltage) {
            let dual = match (set, face) {
                (MusicTv, Face::Marker) => ink(0x170426),
                (MusicTv, _) => ink(0x1AE6EB),
                _ => accent,
            };
            let offset = if set == MusicTv { v(-0.082, 0.086) } else { v(-0.04, 0.048) };
            for (off, c) in [(offset * 1.36, shadow), (offset, dual), (offset * 0.47, shadow)] {
                out.word(&letters, px, a(c, fade * 0.93), Blur::Few, each, &|q| on(q + off));
            }
        }
        let edge = if set == MusicTv { 0.071 } else { 0.045 };
        out.traced(&letters, px, a(shadow, fade * 0.96), (edge * px).max(1.), 1., each, on);
        if set == Cabaret && !paper {
            out.traced(&letters, px, a(accent, fade * 0.64), 0.062 * px, 1., each, on);
        }
        out.tint = tint;
    });
    cx.out.tint = None;
    if hot && matches!(set, Spectrum | Weightless | Chrome) {
        let point = project(tip).unwrap();
        cx.out.haze(a(colour, 0.53 * fade), &|x| ellipse(point, v(0.65, 0.11) * x * px, 14));
        cx.out.fill(&super::super::super::draw::sparkle(point, 0.091 * px), a(if paper { BLACK } else { WHITE }, fade));
    }
}
