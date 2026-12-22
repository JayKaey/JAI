//! Back in Black. The camera approaches the induction coils during the
//! instrumentals and pulls back under the lyrics on the vocal cue.
//! A beat changes current in the light guide, never position or scale.
use super::super::draw::haze_ring;
use super::backdrops::ellipse;
use super::kit::feel;
use super::rock::laid;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::PI;

#[path = "party_reactor.rs"]
pub(super) mod reactor;

const CYAN: Color32 = Color32::from_rgb(73, 222, 255);
const ICE: Color32 = Color32::from_rgb(234, 251, 255);
const AMBER: Color32 = Color32::from_rgb(255, 173, 66);
const GOLD: Color32 = Color32::from_rgb(248, 199, 122);
const CRIMSON: Color32 = Color32::from_rgb(179, 18, 27);
const TITAN_DARK: Color32 = Color32::from_rgb(18, 23, 28);

/// Where the studio take's riff comes in before its first words (s), and when its visor starts to
/// go to standby after them.
const RIFF: f32 = 24.1;
const AFTER: f32 = 228.8;

/// Where the song stands for the suit.
struct Suit {
    /// When the riff comes in (s): the visor has booted by then.
    drop: f32,
    /// How hard the music hits now (0-1): only the reactor's light reads it.
    hit: f32,
    /// How much of each part it is now (they add up to 1): the intro, a verse, the climb to a
    /// chorus, a chorus, a solo, after the last words.
    parts: [f32; 6],
    /// How much nothing is sung now (0-1): the reactor takes the middle.
    free: f32,
    /// How much of the last chorus it is (0-1): overdrive.
    overdrive: f32,
    /// Seconds since the last words.
    since: Option<f32>,
    /// How far the visor has gone to standby (0-1).
    standby: f32,
}

fn suit(cx: &Cx) -> Suit {
    let (t, ph) = (cx.t, &cx.score.phrases);
    let mut f = feel(cx);
    let first = ph.first().map(|p| p.from);
    if first.is_none() {
        f.parts = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    }
    // (The studio take's words come 26.7 s in, give or take two: then its riff and its end are
    // known. Another take boots in a few seconds.)
    let studio = first.filter(|f| (f - 26.67).abs() <= 2.0);
    let drop = studio.map_or_else(|| first.map_or(4.0, |f| (0.15 * f).min(4.0)), |f| (f - RIFF).max(0.0));
    // (A chorus begins after a verse, or after a gap of four seconds; the last to begin is the
    // overdrive.)
    let mut starts = ph.iter().enumerate().filter(|(i, p)| p.chorus && (*i == 0 || !ph[i - 1].chorus || p.from - ph[i - 1].until > 4.0)).map(|(_, p)| p.from);
    let overdrive = f.parts[3] * starts.next_back().map_or(0.0, |s| smooth((t - s + 0.3) / 0.6));
    let since = match cx.score.part(t) {
        Part::Outro { since } if !ph.is_empty() => Some(since),
        _ => None,
    };
    let standby = since.map_or(0.0, |since| match studio {
        Some(first) => smooth((t - (first + AFTER - 16.0)) / 12.0),
        None => smooth((since - 24.0) / 12.0),
    });
    Suit { drop, hit: cx.kick.clamp(0.0, 1.0), parts: f.parts, free: f.free, overdrive, since, standby }
}

/// A readout in narrow capitals `size` units high, its left end, middle or right end (`align` 0,
/// 0.5, 1) at `at`.
fn readout(cx: &mut Cx, words: &str, at: Vec2, size: f32, align: f32, colour: Color32, alpha: f32) {
    if alpha > 0.01 {
        cx.line(Face::Narrow, words, at, [size, 1.1, 0.0, align], holo::a(colour, alpha.min(1.0)));
    }
}

fn shot(cx: &Cx, s: &Suit) -> reactor::Shot {
    let (t, aspect) = (cx.t, cx.half.x / cx.half.y);
    let [intro, _, build, chorus, solo, out] = s.parts;
    let boot = smooth(t / s.drop.max(0.4));
    let catch = 1. - smooth(t / 3.6);
    let intro_card = match cx.score.part(t) {
        Part::Intro { left } => smooth((t - 4.) / 3.) * smooth((left - 6.) / 4.) * smooth((aspect - 1.15) / 0.38),
        _ => 0.,
    };
    let free = smooth(s.free);
    let charge = (0.18 + 0.82 * boot) * (1. - s.standby * 0.92);
    let heat = (0.72 * chorus + 0.5 * build + 0.28 * s.overdrive).min(1.);
    let scan = match cx.score.part(t) {
        Part::Break { long, into } if long > 6. => smooth(into / 4.) * smooth((long - into) / 4.),
        _ => 0.,
    };
    let close = catch * 0.61 + scan * (0.34 + 0.31 * (t * 0.4).cos()) + out * 0.07;
    let radius = mix(0.198 + 0.02 * heat, 0.401 + 0.056 * intro_card + close + 0.014 * (t * 0.27).sin() + 0.15 * catch, free) * aspect.min(1.);
    let x = free * (0.26 * catch - 0.25 * scan * (t * 0.26).sin()) / aspect.max(1.) - 0.361 * intro_card;
    let y = mix(-0.743, 0.086 * catch + 0.129 * scan * (t * 0.35).cos(), free);
    // The emitters slide under the lower fairing during the title and macro shots.
    let deploy = smooth((aspect - 1.10) / 0.25) * (1. - smooth((radius - 0.431) / 0.18)) * (1. - smooth(intro_card / 0.82));
    let deck = [mix(0.315, 0.573, free) * aspect, mix(-0.90, -0.441, free) - (1. - deploy) * 0.90, mix(0.189, 0.445, free) * (aspect / 1.72).min(1.13), deploy];
    reactor::Shot {
        deck,
        lens: [aspect, radius, x, y],
        pose: [
            mix(0.16, 0.109 * (0.35 * t).cos() + 0.23 * scan - 0.21 * catch, free),
            mix(0.048 * (0.31 * t).sin(), (0.247 + 0.22 * solo) * (0.31 * t).sin() - 0.41 * catch + 0.27 * intro_card, free),
            0.074 * (0.24 * t).sin() + 0.39 * catch + 0.18 * scan,
            ((1. - boot) * intro + scan * (0.62 + 0.44 * (0.32 * t).cos()) + 0.18 * s.standby).min(1.),
        ],
        drive: [t, charge, s.hit, heat],
        stage: [free, s.standby, solo, intro_card],
    }
}

/// The two ribbon gauges advance through lines and words. The score rail
/// carries a taller amber tick for each sung phrase of the chorus.
fn instruments(cx: &mut Cx, s: &Suit, light: f32, camera: &reactor::Shot) {
    let (mid, u, h, score) = (cx.mid, cx.u, cx.half, cx.score);
    let unit = h.min_elem();
    let on = |x, y| mid + vec2(h.x * x, h.y * y) * u;
    let colour = holo::mix(CYAN, AMBER, s.parts[3]);
    let ph = &score.phrases;
    let Some(last) = ph.last() else { return };
    let sung = ph.partition_point(|p| p.from <= cx.t);
    let line = sung.checked_sub(1).map_or(0, |i| ph[i].line + 1);
    let word = score.words.partition_point(|w| w.from <= cx.t);
    let span = last.until.max(1.);
    let rail = |t: f32| on(0.48 * ((t / span).clamp(0., 1.) - 0.5), -0.881);
    cx.out.stroke(&[rail(0.), rail(span)], false, 1.8 * u, holo::a(ICE, 0.48 * light));
    if cx.t > 0. {
        cx.out.stroke(&[rail(0.), rail(cx.t)], false, 3. * u, holo::a(colour, light));
    }
    for p in ph {
        let start = rail(p.from);
        let tick = vec2(0., if p.chorus { 13. } else { 6. }) * u;
        cx.out.stroke(&[start, start - tick], false, 1.7 * u, holo::a(if p.chorus { AMBER } else { ICE }, 0.82 * light));
    }
    let here = rail(cx.t);
    cx.out.fill(&[here, here + vec2(-7., 9.) * u, here + vec2(7., 9.) * u], holo::a(ICE, light));
    let sec = cx.t as u32;
    readout(cx, &format!("{:02}:{:02}", sec / 60, sec % 60), vec2(0., -0.949 * h.y), 0.056 * unit, 0.5, ICE, light);
    let projection = light * smooth((camera.lens[0] - 1.43) / 0.21) * smooth((camera.deck[3] - 0.84) / 0.16) * smooth((camera.stage[0] - 0.86) / 0.14);
    // The queued GL callback allocates and draws both projections on this very frame.
    if projection > 0.01 && !reactor::STAGE.failed() {
        for (dir, label) in [(-1., "BREASTPLATE"), (1., "GAUNTLET")] {
            let at = vec2(dir * 0.423 * h.x, -0.577 * h.y);
            readout(cx, label, at, 0.039 * unit, 0.5, ICE, projection);
            for s in [-1., 1.] {
                let a = mid + at * u + vec2(0.157 * s, 0.) * unit * u;
                cx.out.stroke(&[a, a + vec2(0.061 * s, 0.) * unit * u], false, 1.65 * u, holo::a(colour, projection));
            }
        }
    }
    let alpha = light * smooth((h.x / h.y - 0.82) / 0.45) * (1. - camera.stage[0]);
    for (sign, n, total, name) in [(-1., line, last.line + 1, "LINE"), (1., word, score.words.len(), "WORD")] {
        let x = sign * 0.708;
        let y = 0.396;
        let a = if sign < 0. { 0. } else { 1. };
        let at = vec2(x * h.x, y * h.y);
        readout(cx, name, at, 0.036 * unit, a, colour, 0.94 * alpha);
        readout(cx, &format!("{n:02}  /  {total:02}"), at + vec2(0., 0.065 * unit), 0.055 * unit, a, ICE, alpha);
        let fraction = n as f32 / total.max(1) as f32;
        let mark = |k: f32| on(x - sign * 0.154 * k, y + 0.136);
        for i in 0..22 {
            let k = i as f32 / 22.;
            let ink = if k < fraction { holo::a(colour, alpha) } else { holo::a(ICE, 0.39 * alpha) };
            cx.out.stroke(&[mark(k), mark(k) + vec2(-sign * 4., -10.) * u], false, 2.4 * u, ink);
        }
    }
}

pub(super) fn helmet(cx: &mut Cx) {
    let s = suit(cx);
    let camera = shot(cx, &s);
    let (h, t) = (cx.half, cx.t);
    let side = h.min_elem();
    let light = (0.65 + 0.35 * smooth(t / 1.35)) * (1. - s.standby * 0.72);
    if !reactor::STAGE.allocated() || reactor::STAGE.failed() {
        // Still read the instruments on systems with no custom GL callbacks.
        let c = cx.on(vec2(camera.lens[2] * h.x, -camera.lens[3] * h.y));
        let r = camera.lens[1] * h.y * cx.u;
        for (size, ink) in [(1., TITAN_DARK), (0.83, CYAN), (0.77, TITAN_DARK), (0.54, GOLD), (0.50, TITAN_DARK), (0.24, ICE)] {
            cx.out.under.push(eframe::egui::Shape::circle_filled(c, r * size, holo::a(ink, light)));
        }
    }
    reactor::STAGE.project(cx, camera);
    instruments(cx, &s, light, &camera);
    let doing = if let Some(since) = s.since {
        if s.standby > 0.3 {
            "STANDBY"
        } else if since < 3. {
            "TOUCHDOWN"
        } else {
            "COOLING"
        }
    } else if t < s.drop {
        "IGNITION"
    } else if s.parts[4] > 0.3 {
        "SOLO"
    } else if s.overdrive > 0.48 {
        "OVERDRIVE"
    } else if s.parts[3] > 0.5 {
        "FULL POWER"
    } else if s.parts[2] > 0.5 {
        "CHARGING"
    } else {
        "ONLINE"
    };
    let edge = vec2(h.x * 0.917, h.y * 0.928);
    let title = camera.stage[3];
    if title > 0.6 && reactor::STAGE.failed() {
        let alpha = smooth((title - 0.6) / 0.4);
        let x = h.x * (0.385 + 0.056 * (1. - alpha));
        let wide = h.x * 0.60;
        for (i, (line, face, dy, cap, ink)) in [
            ("AC/DC", Face::WideSlanted, -0.309, 0.081, CYAN),
            ("BACK IN", Face::HeavySlanted, -0.104, 0.226, ICE),
            ("BLACK", Face::HeavySlanted, 0.142, 0.274, GOLD),
        ]
        .into_iter()
        .enumerate()
        {
            let size = (wide / text(face, line).width.max(0.2)).min(cap * side);
            let at = vec2(x, dy * side);
            cx.line(face, line, at, [size, 1., 0., 0.5], holo::a(ink, smooth(alpha * 1.35 - 0.14 * i as f32)));
        }
    }
    readout(cx, "AC/DC   /   BACK IN BLACK", -edge, 0.045 * side, 0., ICE, light * (1. - title) * (1. - smooth((camera.lens[1] - 0.64) / 0.33)));
    readout(cx, doing, vec2(edge.x, -edge.y), 0.045 * side, 1., if s.parts[3] > 0.4 { AMBER } else { CYAN }, light);
    let left = match cx.score.part(t) {
        Part::Intro { left } => left,
        Part::Break { long, into } if long > 6. => long - into,
        _ => return,
    };
    if left < 2.45 {
        let alpha = (1. - smooth((s.free - 0.075) / 0.42)) * smooth(left / 0.25);
        readout(cx, "VOCAL LOCK", vec2(0., -0.164 * side), 0.054 * side, 0.5, CYAN, alpha);
        readout(cx, &format!("T  –  {left:.1}"), vec2(0., 0.011 * side), 0.22 * side, 0.5, ICE, alpha);
    }
}

/// A single filament runs the length of the word in its allotted singing time.
fn track(cx: &mut Cx, a: Pos2, b: Pos2, progress: f32, ink: Color32) {
    let (u, fade) = (cx.u, cx.fade);
    let at = a.lerp(b, progress.clamp(0.0, 1.0));
    cx.out.stroke(&[a, b], false, 1.8 * u, holo::a(ink, 0.48 * fade));
    if at != a {
        cx.out.stroke(&[a, at], false, 4.0 * u, holo::a(ink, fade));
    }
    cx.out.haze(holo::lit(ink, 0.8 * fade), &|x| ellipse(at, vec2(48.0, 9.0) * u * x, 16));
    cx.out.fill(&haze_ring(at, 3.8 * u), holo::a(ICE, fade));
}

/// Wide holographic capitals projected on the curve of the glass.
pub(super) fn visor(cx: &mut Cx, phrase: usize) {
    project(cx, phrase, false);
}

/// A brushed metal reflection, with a bright shoulder and a dark horizon.
fn armour(y: f32, now: bool) -> Color32 {
    let low = if now { GOLD } else { CRIMSON };
    let high = if now { ICE } else { GOLD };
    let shoulder = (1. - (y - 0.17).abs() / 0.48).clamp(0., 1.);
    let back = (1. - (y - 0.88).abs() / 0.32).clamp(0., 1.);
    let colour = holo::mix(low, high, 0.07 + 0.73 * shoulder + 0.32 * back);
    holo::mix(colour, TITAN_DARK, 0.48 * (1. - (y - 0.60).abs() / 0.23).clamp(0., 1.))
}

/// Red lacquer and gold, catching a moving reflection as the word lights up.
pub(super) fn repulsor(cx: &mut Cx, phrase: usize) {
    project(cx, phrase, true);
}

fn project(cx: &mut Cx, phrase: usize, metal: bool) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (face, lamp) = match (metal, p.chorus) {
        (true, _) => (Face::Heavy, AMBER),
        (false, true) => (Face::WideSlanted, GOLD),
        (false, false) => (Face::Wide, CYAN),
    };
    let laid = laid(cx, phrase, face, true, [(half.x * 1.35).min(1570.0), (half.y * 0.83).min(790.0), 1.08, -12.0], None);
    let bend = move |q: Vec2| if metal { q } else { q + vec2(0.0, 0.044 * q.x * q.x / half.x - 0.015 * half.y) };
    for l in &laid {
        let w = &score.words[l.j];
        let (since, at, size) = (t - w.from, l.at, l.size);
        let onto = |v: Vec2| Some(mid + bend(at + v * size) * u);
        let waiting = if metal { holo::mix(GOLD, TITAN_DARK, 0.32) } else { rgb(cx.look.next) };
        if since < 0.0 {
            cx.out.word(&l.text, size * u, holo::a(waiting, fade), Blur::None, &|_, _| Some(STILL), &onto);
            continue;
        }
        let now = l.j == word;
        let [up, down] = l.text.reach();
        let wide = l.text.width * size;
        let come = smooth(since / 0.12);
        if now {
            let centre = mid + bend(at) * u;
            cx.out.haze(holo::lit(lamp, 0.21 * fade), &|x| ellipse(centre, vec2(wide * 0.68, size * 0.7) * (0.25 + 0.95 * x) * u, 24));
            let base = |d| mid + bend(at + vec2(d * wide, (down + 0.06) * size)) * u;
            track(cx, base(-0.49), base(0.49), since / (w.to - w.from).max(0.05), lamp);
        }
        if cx.acts && w.act.is_some() && cx.fixed(l.j).is_some() {
            let upper = w.text.to_uppercase();
            let set = Set { own: Some(l.j), ..Set::plain(&upper, face) };
            cx.stamp(
                &set,
                Stand { size, way: Box::new(move |v| Some(bend(at + v * size))), colour: if now { ICE } else { lamp }, alpha: 1.0 },
                1.0,
                Blur::None,
            );
            continue;
        }
        let ink = if now {
            rgb(cx.look.sung)
        } else if p.chorus {
            GOLD
        } else {
            rgb(cx.look.past)
        };
        if metal {
            cx.out.word(&l.text, size * u, holo::a(holo::mix(CRIMSON, Color32::BLACK, 0.58), fade), Blur::None, &|_, _| Some(STILL), &|v| {
                onto(v + vec2(0.02, 0.035))
            });
        }
        cx.out.shade = Some(Box::new(move |v: Vec2| {
            let y = ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0);
            let surface = if metal { armour(y, now) } else { holo::mix(ink, lamp, if now { 0.32 * y } else { 0.6 * y }) };
            holo::mix(waiting, surface, 0.4 + 0.6 * come)
        }));
        cx.out.word(&l.text, size * u, holo::a(ICE, fade), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.shade = None;
        cx.out.outline(&l.text, size * u, holo::a(if now { ICE } else { lamp }, 0.82 * fade), (0.02 * size).min(2.4) * u, 1.0, &onto);
        let pass = since / (w.to - w.from).clamp(0.18, 0.8);
        if now && pass < 1.0 {
            let g = mid + bend(at + vec2(mix(-wide / 2.0 - size, wide / 2.0 + size, smooth(pass)), 0.0)) * u;
            let across = Vec2::angled(1.2 + PI / 2.0);
            let band = 0.14 * size * u;
            let mark = cx.out.mark();
            cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, 0.5 * fade), Blur::None, &|_, _| Some(STILL), &onto);
            cx.out.keep(mark, &|q| band - (q - g).dot(across).abs());
        }
    }
}
