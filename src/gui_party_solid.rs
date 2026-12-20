//! The party lyrics' styles that stand in a room of their own: Blocks and Tumble.

use super::*;

/// Letters of solid block that fall onto a floor which mirrors them; the words before stand
/// further back, and the eye swings to the other side with every word.
pub(super) fn blocks(cx: &mut Cx, phrase: usize) {
    const FAR: f32 = 1700.0;
    const DEEP: f32 = 0.34;
    const FLOOR: f32 = 205.0;
    let (score, look) = (cx.score, *cx.look);
    let own = cx.own(phrase, 2);
    cx.shutter = QUICK;
    let (word, first) = (own.end - 1, score.phrases[phrase].first);
    let side = |j: usize| if j % 2 == 0 { 0.4 } else { -0.4 };
    let turn = move |t: f32| side(first) + (first + 1..=word).map(|j| (side(j) - side(j - 1)) * spring(t - score.words[j].from, 0.55, 0.95)).sum::<f32>() + 0.06 * (t * 0.6).sin();
    let (sung, past, depth, ground) = (rgb(look.sung), rgb(look.past), rgb(look.depth), rgb(look.ground));
    // (The word before leaves as the new one falls: none stands behind another.)
    for j in own.filter(|j| j + 1 >= word) {
        let w = &score.words[j];
        let front = j == word;
        let leave = if front { 1.0 } else { 1.0 - smooth((cx.t - score.words[word].from) / 0.2) };
        if leave <= 0.0 {
            continue;
        }
        let set = Set { falls: Some(w.from), ..cx.word(j, false) };
        let size = cx.fit(&set, 350.0, (cx.half.x * 1.35).min(1250.0));
        let face = if front { sung } else { past };
        let layers = if front { 22 } else { 9 };
        for mirrored in [true, false] {
            let (mid, u) = (cx.mid, cx.u);
            if mirrored {
                // (The floor shows them fainter the deeper they go.)
                let (face, fade) = (holo::mix(ground, face, 0.42), cx.fade);
                cx.out.tint = Some(Box::new(move |at| { let down = ((at.y - mid.y) / u - FLOOR) / 210.0; holo::a(face, fade * (1.0 - smooth(down)) * 0.6) }));
            }
            for k in (0..=layers).rev().filter(|k| !mirrored || *k == 0) {
                let deep = k as f32 / layers as f32;
                let colour = if k == 0 { face } else { holo::mix(holo::mix(ground, if front { depth } else { face }, 0.85), ground, deep * 0.55) };
                let place = |t: f32| {
                    let back = (flow(&score.words, t, first, 0.36) - j as f32).max(0.0) * 1050.0;
                    let pose = [turn(t), 0.3];
                    let way: Way = Box::new(move |v| {
                        let up = (0.36 - v.y) * size;
                        seen([v.x * size, FLOOR + if mirrored { up + 10.0 } else { -up }, back + (deep - 0.5) * DEEP * size], pose, FAR).map(|(at, _)| at)
                    });
                    Stand { size, way, colour, alpha: leave * smooth((t - w.from) / 0.2) * (1.0 - smooth((back - 1300.0) / 800.0)) }
                };
                let now = place(cx.t);
                cx.stamp(&set, now, 1.0, if k == 0 { Blur::None } else { Blur::Few });
            }
            cx.out.tint = None;
        }
    }
}

/// A box that turns its next side to Sir with every word, as wide as that word.
pub(super) fn tumble(cx: &mut Cx, phrase: usize) {
    const FAR: f32 = 2300.0;
    const HALF: f32 = 215.0;
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (from, ground) = (score.words[word].from, rgb(look.ground));
    let sizes: Vec<f32> = (word.saturating_sub(1).max(p.first)..=word).map(|j| cx.fit(&cx.word(j, false), 345.0, (cx.half.x * 1.34).min(1280.0))).collect();
    let wide = |j: usize, size: f32| cx.wide(&cx.word(j, false)) * size / 2.0 + 80.0;
    let (last, now) = (wide(word.saturating_sub(1).max(p.first), sizes[0]), wide(word, *sizes.last().unwrap_or(&200.0)));
    let half = mix(last, now, spring(t - from, 0.3, 0.8));
    // (A quarter turn to each word; seen from a little above, from the left and the right in turn.)
    let turned = flow(&score.words, t, p.first, 0.34) - word as f32;
    let aside = |j: usize| if j % 2 == 0 { 0.3 } else { -0.3 };
    let pose = [mix(aside(word + 1), aside(word), spring(t - from, 0.45, 0.95)) + 0.05 * (t * 0.7).sin(), 0.24 + 0.04 * (t * 0.9).cos()];
    let hop = -70.0 * (((t - from) / 0.3).clamp(0.0, 1.0) * std::f32::consts::PI).sin();
    let on = move |x: f32, y: f32, angle: f32| {
        let (sin, cos) = angle.sin_cos();
        seen([x, y * cos + HALF * sin, y * sin - HALF * cos], pose, FAR).map(|(at, _)| at + vec2(0.0, 10.0 + hop))
    };
    let side = |cx: &mut Cx, ring: [Option<Vec2>; 4], colour: Color32| {
        let Some(ring) = ring.into_iter().collect::<Option<Vec<Vec2>>>() else { return false };
        // (Only what faces the eye.)
        if (ring[1] - ring[0]).rot90().dot(ring[2] - ring[1]) >= 0.0 {
            return false;
        }
        let ring: Vec<Pos2> = ring.into_iter().map(|v| cx.on(v)).collect();
        cx.out.fill(&ring, holo::a(colour, cx.fade));
        cx.out.stroke(&ring, true, 3.0 * cx.u, holo::a(Color32::WHITE, 0.35 * cx.fade));
        true
    };
    let shade = holo::mix(rgb(look.depth), ground, 0.55);
    for end in [-1.0, 1.0] {
        let corner = |y: f32, z: f32| { let (sin, cos) = (turned * -FRAC_PI_2).sin_cos(); seen([end * half, y * cos - z * sin, y * sin + z * cos], pose, FAR).map(|(at, _)| at + vec2(0.0, 10.0 + hop)) };
        let ring = [corner(-HALF, end * HALF), corner(-HALF, -end * HALF), corner(HALF, -end * HALF), corner(HALF, end * HALF)];
        side(cx, ring, shade);
    }
    for (k, j) in (word as i64 - 2..=word as i64 + 1).enumerate() {
        let angle = (j as f32 - word as f32 - turned) * FRAC_PI_2;
        let (colour, ink) = [(look.sung, look.ground), (look.mark, look.on_mark), (look.past, look.ground)][j.rem_euclid(3) as usize];
        // (The light falls on what faces the eye.)
        let light = 0.45 + 0.55 * angle.cos().max(0.0);
        let shows = side(cx, [on(-half, -HALF, angle), on(half, -HALF, angle), on(half, HALF, angle), on(-half, HALF, angle)], holo::mix(ground, rgb(colour), light));
        if shows && (p.first..=word).contains(&(j as usize)) && k > 0 {
            let size = if j as usize == word { sizes[sizes.len() - 1] } else { sizes[0] }.min((2.0 * half - 60.0) / cx.wide(&cx.word(j as usize, false)));
            let way: Way = Box::new(move |v| on(v.x * size, v.y * size, angle));
            cx.stamp(&Set { on: Some(rgb(colour)), ..cx.word(j as usize, false) }, Stand { size, way, colour: rgb(ink), alpha: 1.0 }, 1.0, Blur::None);
        }
    }
}
