//! Juke Box Hero (Foreigner): a classic-rock jukebox. The verses stand backstage in charcoal dark
//! under a chrome arch; the chorus steps into the stadium lights, which only ease up in
//! brightness. Nothing moves with the beat: the lights hang still (a slow sway by the clock) and
//! the bulbs of the arch glow steadily.

use super::super::draw::haze_ring;
use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;

/// How far the stadium lights are up (0-1): they ease in over a second at a chorus line and out
/// after it (the lines of one chorus overlap, so the lights stay).
fn lift(cx: &Cx) -> f32 {
    let t = cx.t;
    cx.score.phrases.iter().filter(|p| p.chorus).map(|p| smooth((t - p.from + 0.4) / 1.0) * (1.0 - smooth((t - p.until) / 1.4))).fold(0.0, f32::max)
}

/// Bold capitals, as on a concert poster: the sung word is lit, those before it stay in tungsten,
/// those to come stand in a dim warm cream. A crimson shadow lies under each, deeper in a chorus.
pub(super) fn marquee(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (lit, amber, chrome, crimson) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.next), rgb(cx.look.depth));
    let up = lift(cx);
    let face = Face::Heavy;
    let said: Vec<String> = score.words[p.first..p.first + p.n].iter().map(|w| w.text.to_uppercase()).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let (mut low, mut high, mut wide) = (f32::MIN, f32::MAX, 1.0f32);
    let mut laid = Vec::with_capacity(words.len());
    // (Every line at the size of the smallest, so a chorus reads as one block.)
    let lines = block(face, &words, (half.x * 1.3).min(1150.0), half.y * 0.62, 1.0);
    let least = lines.iter().map(|l| l.1).fold(f32::MAX, f32::min);
    let count = lines.len() as f32;
    for (k, (range, _, _)) in lines.into_iter().enumerate() {
        let (size, dy) = (least, (k as f32 + 0.5 - count / 2.0) * least);
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let own = text(face, words[i]);
            let x = (text(face, &words[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size;
            let [above, below] = own.reach();
            (low, high) = (low.max(dy + below * size), high.min(dy - above * size));
            wide = wide.max(x.abs() + own.width * size * 0.5);
            laid.push((p.first + i, own, vec2(x, dy), size));
        }
    }
    // (A dark veil behind the block keeps the words readable over the beams and the grille.)
    let veil = vec2(wide + 90.0, (low - high) * 0.5 + 70.0) * u;
    let centre = mid + vec2(0.0, (low + high) * 0.5) * u;
    cx.out.haze(holo::a(Color32::BLACK, 0.5 * fade), &|x| ellipse(centre, veil * (0.5 + 0.6 * x), 30));
    for (j, own, at, size) in laid {
        let w = &score.words[j];
        let since = t - w.from;
        let [above, below] = own.reach();
        let wait = smooth((t - p.from + 0.3) / 0.5) * fade;
        let onto = |at: Vec2| move |v: Vec2| Some(mid + (at + v * size) * u);
        if since < 0.0 {
            cx.out.word(&own, size * u, holo::a(chrome, 0.95 * wait), Blur::None, &|_, _| Some(STILL), &onto(at));
            continue;
        }
        let held = (w.to - w.from).max(0.3);
        let on = smooth(since / 0.25) * (1.0 - smooth((since - held) / 1.2));
        let body = holo::mix(holo::mix(chrome, amber, smooth(since / 0.3)), lit, on);
        let arrive = smooth(since / 0.2) * fade;
        if j == word {
            let round = vec2(own.width * size * 0.5 + 0.5 * size, (above + below) * size * 0.5 + 0.4 * size) * u;
            let c = mid + (at + vec2(0.0, 0.0)) * u;
            cx.out.haze(holo::a(amber, (0.16 + 0.14 * up) * arrive), &|x| ellipse(c, round * (0.5 + 0.7 * x), 24));
        }
        // (The shadow: crimson, down and to the right, a little deeper while the lights are up.)
        let drop = at + vec2(3.0 + 2.0 * up, 4.0 + 2.0 * up);
        cx.out.word(&own, size * u, holo::a(crimson, (0.55 + 0.35 * up) * arrive), Blur::None, &|_, _| Some(STILL), &onto(drop));
        let (top, bottom) = (holo::mix(body, Color32::WHITE, 0.22 * on + 0.06), holo::mix(body, crimson, 0.18));
        cx.out.shade = Some(Box::new(move |v: Vec2| holo::mix(top, bottom, ((v.y + above) / (above + below).max(0.1)).clamp(0.0, 1.0))));
        cx.out.word(&own, size * u, holo::a(Color32::WHITE, arrive), Blur::None, &|_, _| Some(STILL), &onto(at));
        cx.out.shade = None;
    }
}

/// Backstage to the stage: charcoal dark with a fine grille cloth over the whole screen, a chrome
/// jukebox arch across the top with steady bulbs and pinstripes, three angled stadium lights from
/// above (faint in the verses, up in the chorus) and a warm pool on the boards. Between the sung
/// words the title stands lit in the middle.
pub(super) fn arena(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let (gold, crimson, ground) = (rgb(cx.look.mark), rgb(cx.look.depth), rgb(cx.look.ground));
    let [amber, _, chrome] = cx.look.glow.map(rgb);
    let f = super::kit::feel(cx);
    let up = lift(cx);
    // (The scene settles down after the last words.)
    let on_air = 1.0 - 0.45 * f.parts[5];
    let floor = 0.72 * half.y;
    // (The dark: charcoal at the top, a touch of warmth at the boards.)
    let top = holo::mix(ground, Color32::BLACK, 0.4);
    let bottom = holo::mix(ground, crimson, 0.1 + 0.05 * up);
    cx.out.net(2, 6, &|a, b| (on((a * 2.0 - 1.0) * half.x, (b * 2.0 - 1.0) * half.y), holo::mix(top, bottom, b * b)));
    // (An amp's grille cloth over the whole screen, very faint, fading towards the edges.)
    let mut x = -half.x + 6.0;
    while x < half.x {
        let edge = 1.0 - 0.7 * (x / half.x).powi(2);
        cx.out.stroke(&[on(x, -half.y), on(x, half.y)], false, 1.0 * u, holo::a(chrome, 0.035 * edge));
        x += 14.0;
    }
    // (The boards: a horizon, the seams running to the viewer, and a warm pool of floor light.)
    let seam = holo::a(chrome, 0.04 + 0.04 * up);
    cx.out.stroke(&[on(-half.x, floor), on(half.x, floor)], false, 1.4 * u, holo::a(gold, 0.2 + 0.2 * up));
    for k in -6..=6 {
        let x = k as f32 / 6.0;
        cx.out.stroke(&[on(x * half.x * 0.5, floor), on(x * half.x * 1.7, half.y)], false, 1.0 * u, seam);
    }
    let pool = on(0.0, floor + 0.1 * half.y);
    cx.out.haze(holo::a(amber, (0.1 + 0.1 * up) * on_air), &|x| ellipse(pool, vec2(half.x * 0.75, 0.2 * half.y) * (0.3 + 0.7 * x) * u, 32));
    // (The stadium lights: three still beams from the rig above the arch, slowly swaying.)
    for (k, (rig, aim)) in [(-0.55f32, -0.2f32), (0.0, 0.0), (0.55, 0.2)].into_iter().enumerate() {
        let sway = 0.05 * half.x * (t * 0.11 + k as f32 * 2.1).sin();
        let (from, to) = (on(rig * half.x, -0.8 * half.y), on(aim * half.x + sway, floor));
        let spread = 60.0 + 0.11 * half.x;
        let colour = if k == 1 { holo::mix(chrome, amber, 0.35) } else { amber };
        let strength = (0.16 + 0.16 * up) * on_air;
        cx.out.net(5, 8, &|a, b| {
            let side = a * 2.0 - 1.0;
            let along = from + (to - from) * b;
            let across = vec2(to.y - from.y, from.x - to.x).normalized();
            (along + across * side * (14.0 + spread * b) * u, holo::a(colour, (1.0 - side.abs()).powf(1.7) * strength * (1.0 - 0.45 * b)))
        });
    }
    // (The arch: a band of chrome over the top, its lower edge arching up in the middle, gold
    // pinstripes along both edges and steady bulbs between; the bulbs glow a little more with
    // the lights and breathe slowly, all together.)
    let span = 0.94 * half.x;
    let lower = |x: f32| -0.74 * half.y - 0.07 * half.y * (1.0 - (x / half.x).powi(2));
    let upper = |x: f32| lower(x) - 0.1 * half.y;
    cx.out.net(48, 3, &|a, b| {
        let x = (a * 2.0 - 1.0) * span;
        let shine = [0.34, 0.1, 0.2][(b * 2.0).round() as usize];
        (on(x, mix(upper(x), lower(x), b)), holo::a(holo::mix(ground, chrome, shine), 0.95 * on_air))
    });
    let edge = |f: &dyn Fn(f32) -> f32| -> Vec<Pos2> { (0..=48).map(|k| { let x = (k as f32 / 24.0 - 1.0) * span; on(x, f(x)) }).collect() };
    cx.out.stroke(&edge(&upper), false, 2.4 * u, holo::a(chrome, 0.5 * on_air));
    cx.out.stroke(&edge(&|x| lower(x) + 6.0), false, 1.2 * u, holo::a(gold, (0.35 + 0.2 * up) * on_air));
    cx.out.stroke(&edge(&|x| upper(x) + 6.0), false, 1.0 * u, holo::a(gold, 0.25 * on_air));
    // (A thin chrome pinstripe down both sides closes the frame, and the curtains' crimson warms
    // its edges.)
    for side in [-1.0f32, 1.0] {
        let (top, foot) = (on(side * span, upper(side * span)), on(side * span, 0.95 * half.y));
        cx.out.stroke(&[top, foot], false, 2.0 * u, holo::a(chrome, 0.45 * on_air));
        cx.out.stroke(&[top + vec2(-side * 6.0 * u, 0.0), foot + vec2(-side * 6.0 * u, 0.0)], false, 1.0 * u, holo::a(gold, (0.2 + 0.15 * up) * on_air));
        let c = on(side * half.x, 0.0);
        cx.out.haze(holo::a(crimson, (0.3 + 0.12 * up) * on_air), &|x| ellipse(c, vec2(0.3 * half.x, 1.0 * half.y) * (0.4 + 0.7 * x) * u, 32));
    }
    let burn = (0.45 + 0.55 * up) * (0.94 + 0.06 * (t * 0.5).sin()) * on_air;
    let n = ((half.x * 2.0) / 66.0).round().max(4.0) as usize;
    for i in 0..n {
        let x = -span + span * 2.0 * (i as f32 + 0.5) / n as f32;
        let c = on(x, (lower(x) + upper(x)) * 0.5);
        cx.out.haze(holo::a(gold, 0.16 * burn), &|x| haze_ring(c, (6.0 + 10.0 * x) * u));
        cx.out.fill(&circle(c, 3.6 * u), holo::mix(gold, Color32::WHITE, 0.45 * burn).gamma_multiply(0.35 + 0.65 * burn));
    }
    // (While nothing is sung, the title is lit in the middle, in poster capitals.)
    let free = match cx.score.part(t) {
        Part::Verse | Part::Chorus => 0.0,
        _ => f.free,
    } * on_air;
    if free > 0.01 && !cx.title.is_empty() {
        let title = cx.title.to_uppercase();
        let size = (0.3 * half.y).min((half.x * 1.35) / text(Face::Heavy, &title).width.max(0.5));
        let ink = holo::mix(rgb(cx.look.sung), gold, 0.25);
        let width = text(Face::Heavy, &title).width * size;
        let (x, y) = (-width * 0.5, -0.1 * half.y);
        cx.line(Face::Heavy, &title, vec2(x + 3.0, y + 4.0), [size, 1.0, 0.0, 0.0], holo::a(crimson, 0.8 * free));
        cx.line(Face::Heavy, &title, vec2(x, y), [size, 1.0, 0.0, 0.0], holo::a(ink, free));
    }
}
