//! Section weights for the handcrafted shows and a continuous light field for the other songs.

use super::*;
use crate::party_scenes::Light;
use crate::party_styles::Part;

/// Where the song stands for its scene (Back In Black's helmet reads it too).
pub(super) struct Feel {
    /// How much it is in each part now (they cross over, and add up to 1): the intro, a verse, the
    /// climb to a chorus, a chorus, a solo, the outro.
    pub(super) parts: [f32; 6],
    /// How much nothing is sung now (0-1).
    pub(super) free: f32,
}

pub(super) fn feel(cx: &Cx) -> Feel {
    feel_at(cx, cx.t)
}

/// Where the song stands at the moment `t`.
fn feel_at(cx: &Cx, t: f32) -> Feel {
    let ph = &cx.score.phrases;
    let mut f = Feel { parts: [0.0; 6], free: 0.0 };
    if ph.is_empty() {
        // (A song without words stands between a chorus and a solo all through: its loudness
        // would pump the scene.)
        (f.parts, f.free) = ([0.0, 0.0, 0.0, 0.5, 0.5, 0.0], 1.0);
        return f;
    }
    // (In a chorus, or within a little of one; climbing to the next in the six seconds before it.)
    let done = ph.partition_point(|p| p.until <= t);
    let (last, next) = (done.checked_sub(1).map(|i| &ph[i]), ph.get(done));
    let chorus = match (last, next) {
        (_, Some(n)) if n.from <= t => f32::from(u8::from(n.chorus)),
        (Some(l), Some(n)) if l.chorus && n.chorus => 1.0,
        (Some(l), _) if l.chorus => 1.0 - smooth((t - l.until) / 2.5),
        _ => 0.0,
    };
    let coming = ph[done..].iter().find(|p| p.chorus).map_or(f32::MAX, |p| p.from - t);
    let build = if coming > 0.0 && coming < 6.0 { smooth(1.0 - coming / 6.0) * (1.0 - chorus) } else { 0.0 };
    let verse = (1.0 - chorus - build).max(0.0);
    match cx.score.part(t) {
        Part::Intro { left } => {
            let climb = smooth(1.0 - left / 6.0);
            (f.parts, f.free) = ([1.0 - climb, 0.0, climb, 0.0, 0.0, 0.0], smooth((left - 0.3) / 2.0));
        }
        Part::Outro { since } => {
            let out = smooth(since / 2.5);
            f.parts = [0.0, verse * (1.0 - out), 0.0, chorus * (1.0 - out), 0.0, out];
            f.free = smooth((since - 0.5) / 2.0);
        }
        Part::Break { long, into } => {
            // (A long break is a solo.)
            let open = if long > 6.0 { smooth(into / 2.0) * smooth((long - into - 0.3) / 2.0) } else { 0.0 };
            let solo = open * (1.0 - build);
            let rest = 1.0 - solo;
            f.parts = [0.0, verse * rest, build, chorus * rest, solo, 0.0];
            f.free = open;
        }
        _ => f.parts = [0.0, verse, build, chorus, 0.0, 0.0],
    }
    let sum: f32 = f.parts.iter().sum();
    f.parts.iter_mut().for_each(|p| *p /= sum.max(1e-3));
    f
}

/// Diffuse illumination over the whole frame. No geometry follows the beat. Time is the
/// playback position, so the mesh can be sampled in any order, including after a seek.
pub(super) fn paint(cx: &mut Cx, key: &str) {
    let Some(song) = crate::party_scenes::find(key) else { return };
    let (mid, half, look) = (cx.mid, cx.half * cx.u, cx.look);
    let angle = Rot2::from_angle(song.direction.to_radians());
    let t = cx.t * song.drift;
    let (wave, drift) = t.sin_cos();
    let centre = song.offset + 0.09 * wave;
    let band = |x: f32| 1.0 / (1.0 + x * x);
    let bright = look.air == Air::Plain;
    let [a, b, c] = look.glow.map(|rgb| rgb.map(f32::from));
    let (cols, rows) = if half.x >= half.y { (57, 35) } else { (35, 57) };
    cx.out.net(cols, rows, &|x, y| {
        let p = vec2(2.0 * x - 1.0, 2.0 * y - 1.0);
        let q = angle * p;
        let (u, v) = (q.x, q.y - centre);
        let fold = (u * 3.2 + t).sin();
        let (warm, cold, rim) = match song.light {
            Light::Dusk => (band(5.0 * v), smooth(-v * 1.5), band(18.0 * v) * smooth(u + 0.7)),
            Light::Silk => {
                let d = v + 0.3 * fold;
                (band(7.0 * d), band(3.2 * (d + 0.38 + 0.24 * u)), band(14.0 * (d + 0.14)))
            }
            Light::Shafts => {
                let d = (u - 0.13 * wave) / (1.9 + v * 0.62);
                let beams = band(13.0 * (d + 0.28)) + 0.47 * band(26.0 * (d + 0.11));
                (beams * smooth(0.7 - 0.5 * q.y), band(4.0 * (d - 0.32)), band(7.0 * (v + 0.4 * u)))
            }
            Light::Mist => {
                let haze = (v * 3.7 - t + 0.8 * fold).sin();
                (band(2.5 * (u + 0.65 + 0.22 * haze)), band(2.2 * (v + 0.28 * fold)), band(4.0 * (q.y - u - 0.2 * haze)))
            }
            Light::Flare => {
                let d = u - 0.72 * drift;
                (band(2.3 * d) * band(5.2 * v), band(2.2 * (q.y + centre)), band(22.0 * v) * band(1.7 * d))
            }
            Light::Tide => {
                let depth = v + 0.21 * fold + 0.08 * (6.0 * u - 0.8 * t).cos();
                (band(4.5 * depth), smooth(0.38 - q.y), band(11.0 * (depth - 0.22)) * smooth(u + 0.65))
            }
            Light::Veil => {
                let d = u + 0.26 * (3.4 * v - t).cos();
                (band(4.3 * (d - centre)), band(3.4 * (d + centre)), band(10.0 * (d + 0.4 * v)) * smooth(q.y))
            }
            Light::Split => (smooth(2.1 * (v - 0.27 * u)), smooth(-1.6 * (v + 0.25)), band(16.0 * v)),
        };
        // Reserve the focal area for the type. The light rolls off again in the corners.
        let rr = p.length_sq();
        let level = (0.25 + 0.75 * smooth(rr * 1.8)) * (1.0 - 0.74 * smooth(rr - 0.80));
        let [r, g, b] = std::array::from_fn(|i| {
            let glow = 0.47 * warm * a[i] + 0.33 * cold * b[i] + 0.15 * rim * c[i];
            let base = f32::from(look.ground[i]);
            (base + level * if bright { -0.22 * (255.0 - glow) } else { glow }).round() as u8
        });
        (mid + p * half, Color32::from_rgb(r, g, b))
    });
}
