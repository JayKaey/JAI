//! The people of Block World: players in their real skins, the fairy's glass wings, items as the
//! game extrudes them, and a hanging line. Everything is built anew each frame as meshes in world
//! space (blocks: x east, y up, z south). Nothing here touches the graphics card.

use crate::mc_world::*;
use std::f32::consts::FRAC_PI_2;

/// One skin pixel in blocks, for a player of size 1.
const PX: f32 = 0.9375 / 16.0;

// ------------------------------------------------------------------------------- poses ----

/// How a player's joints are turned, each as [pitch, yaw, roll] in radians about the joint.
/// For arms and legs a positive pitch swings the limb forward (toward the character's front), a
/// positive roll swings its tip toward the character's left (+x at yaw 0). For the head a
/// positive pitch looks down; for the body it leans forward, turning the head and arms with it
/// about the hips. Yaw turns toward +x at yaw 0 (the character's left).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub head: V3,
    pub body: V3,
    pub arm_r: V3,
    pub arm_l: V3,
    pub leg_r: V3,
    pub leg_l: V3,
}

impl Pose {
    /// Standing at rest.
    pub const STAND: Pose = Pose { head: [0.0; 3], body: [0.0; 3], arm_r: [0.0; 3], arm_l: [0.0; 3], leg_r: [0.0; 3], leg_l: [0.0; 3] };

    /// Walking: arms and legs swing against each other as `phase` (radians) runs on.
    pub fn walk(phase: f32) -> Pose {
        let s = phase.sin();
        Pose { body: [0.0, s * 0.06, 0.0], arm_r: [-s * 0.7, 0.0, 0.0], arm_l: [s * 0.7, 0.0, 0.0], leg_r: [s * 0.8, 0.0, 0.0], leg_l: [-s * 0.8, 0.0, 0.0], ..Pose::STAND }
    }

    /// Running: a wider stride, a lean forward and the head held up.
    pub fn run(phase: f32) -> Pose {
        let s = phase.sin();
        Pose { head: [-0.2, 0.0, 0.0], body: [0.25, s * 0.12, 0.0], arm_r: [-s * 1.1, 0.0, -0.1], arm_l: [s * 1.1, 0.0, 0.1], leg_r: [s * 1.1, 0.0, 0.0], leg_l: [-s * 1.1, 0.0, 0.0] }
    }

    /// Flailing as he drops: arms up and thrashing, legs kicking, `t` in seconds.
    pub fn fall(t: f32) -> Pose {
        let (a, b) = ((t * 11.0).sin(), (t * 9.0).cos());
        Pose { head: [-0.15, 0.0, 0.1 * a], body: [0.0, 0.0, 0.05 * b], arm_r: [2.4 + 0.5 * a, 0.0, -0.5 + 0.3 * b], arm_l: [2.4 - 0.5 * a, 0.0, 0.5 - 0.3 * b], leg_r: [0.5 * b, 0.0, -0.1], leg_l: [-0.5 * b, 0.0, 0.1] }
    }

    /// Leaping: arms thrown back and legs split more as `t` (0-1) goes on.
    pub fn leap(t: f32) -> Pose {
        let k = t.clamp(0.0, 1.0);
        Pose { head: [-0.2 * k, 0.0, 0.0], body: [0.3 * k, 0.0, 0.0], arm_r: [-(0.6 + 0.7 * k), 0.0, -0.2], arm_l: [-(0.6 + 0.7 * k), 0.0, 0.2], leg_r: [0.9 * k, 0.0, -0.1], leg_l: [-0.7 * k, 0.0, 0.1] }
    }

    /// Limbs let go, for a body lying down (the caller turns the whole body).
    pub fn lie() -> Pose {
        Pose { head: [0.0, 0.0, 0.05], body: [0.0; 3], arm_r: [0.05, 0.0, -0.1], arm_l: [0.05, 0.0, 0.1], leg_r: [0.0, 0.0, -0.05], leg_l: [0.0, 0.0, 0.05] }
    }

    /// Hovering softly: arms a little out, legs dangling and drifting, `t` in seconds.
    pub fn float(t: f32) -> Pose {
        let (s, c) = ((t * 1.6).sin(), (t * 1.1).cos());
        Pose { head: [0.05 * s, 0.1 * c, 0.03 * s], body: [0.03 * c, 0.0, 0.0], arm_r: [0.15 + 0.06 * s, 0.0, -0.35 - 0.05 * c], arm_l: [0.15 - 0.06 * s, 0.0, 0.35 + 0.05 * c], leg_r: [0.08 * s, 0.0, -0.05], leg_l: [-0.08 * s, 0.0, 0.05] }
    }

    /// The right arm stretched forward by `amount` (0 at his side, 1 level), the head following.
    pub fn reach(amount: f32) -> Pose {
        let k = amount.clamp(0.0, 1.0);
        Pose { head: [0.1 * k, 0.0, 0.0], arm_r: [FRAC_PI_2 * k, 0.0, 0.0], ..Pose::STAND }
    }

    /// Sitting: legs level in front, arms resting on them.
    pub fn sit() -> Pose {
        Pose { arm_r: [0.4, 0.0, -0.1], arm_l: [0.4, 0.0, 0.1], leg_r: [FRAC_PI_2, 0.0, -0.05], leg_l: [FRAC_PI_2, 0.0, 0.05], ..Pose::STAND }
    }

    /// `a` at 0, `b` at 1, each joint blended between.
    pub fn mix(a: &Pose, b: &Pose, k: f32) -> Pose {
        Pose { head: lerp(a.head, b.head, k), body: lerp(a.body, b.body, k), arm_r: lerp(a.arm_r, b.arm_r, k), arm_l: lerp(a.arm_l, b.arm_l, k), leg_r: lerp(a.leg_r, b.leg_r, k), leg_l: lerp(a.leg_l, b.leg_l, k) }
    }
}

// ------------------------------------------------------------------------------ players ----

/// A player to draw.
#[derive(Clone, Debug)]
pub struct Player {
    /// The skin's layer among the big pictures (a 64 x 64 skin).
    pub big: u16,
    /// Slim arms (3 pixels wide) instead of classic ones (4).
    pub slim: bool,
    /// Where his feet stand.
    pub at: V3,
    /// Pitch, yaw and roll of the whole body about its middle, 0.9 blocks above the feet; yaw 0 faces +z.
    pub turn: V3,
    /// 1 is the game's player, 1.875 blocks tall.
    pub size: f32,
    pub pose: Pose,
    /// The light he stands in (shade, sky, block); the fourth value is replaced by `glow`.
    pub light: [u8; 4],
    pub tint: [u8; 4],
    pub glow: u8,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Head,
    Torso,
    Arm,
    Leg,
}

/// One part of the model, in skin pixels: its box, its joint, and where its two layers lie in the skin.
struct Part {
    lo: V3,
    hi: V3,
    pivot: V3,
    uv: [f32; 2],
    over: [f32; 2],
    grow: f32,
    kind: Kind,
}

/// The six parts: head, body, right arm, left arm, right leg, left leg.
fn parts(slim: bool) -> [Part; 6] {
    let part = |lo, hi, pivot, uv, over, grow, kind| Part { lo, hi, pivot, uv, over, grow, kind };
    let (w, y0, y1, py) = if slim { (3.0, 11.5, 23.5, 21.5) } else { (4.0, 12.0, 24.0, 22.0) };
    [
        part([-4.0, 24.0, -4.0], [4.0, 32.0, 4.0], [0.0, 24.0, 0.0], [0.0, 0.0], [32.0, 0.0], 0.5, Kind::Head),
        part([-4.0, 12.0, -2.0], [4.0, 24.0, 2.0], [0.0; 3], [16.0, 16.0], [16.0, 32.0], 0.25, Kind::Torso),
        part([-4.0 - w, y0, -2.0], [-4.0, y1, 2.0], [-5.0, py, 0.0], [40.0, 16.0], [40.0, 32.0], 0.25, Kind::Arm),
        part([4.0, y0, -2.0], [4.0 + w, y1, 2.0], [5.0, py, 0.0], [32.0, 48.0], [48.0, 48.0], 0.25, Kind::Arm),
        part([-3.9, 0.0, -2.0], [0.1, 12.0, 2.0], [-1.9, 12.0, 0.0], [0.0, 16.0], [0.0, 32.0], 0.25, Kind::Leg),
        part([-0.1, 0.0, -2.0], [3.9, 12.0, 2.0], [1.9, 12.0, 0.0], [16.0, 48.0], [0.0, 48.0], 0.25, Kind::Leg),
    ]
}

/// A box of size (w, h, d) at (u, v) in the skin, as `box_faces` takes it: east is the
/// character's left side, west its right side, south its front, north its back.
fn unwrap(layer: u16, [u, v]: [f32; 2], [w, h, d]: [f32; 3]) -> [Option<FaceTex>; 6] {
    let t = |x: f32, y: f32, a: f32, b: f32| Some(FaceTex { layer, uv: [x / 64.0, y / 64.0, (x + a) / 64.0, (y + b) / 64.0] });
    [t(u + d + w, v + d, d, h), t(u, v + d, d, h), t(u + d, v, w, d), t(u + d + w, v, w, d), t(u + d, v + d, w, h), t(u + 2.0 * d + w, v + d, w, h)]
}

/// `rot` about `pivot`.
fn about(pivot: V3, rot: &Affine) -> Affine {
    Affine::at(pivot).then_inner(rot).then_inner(&Affine::at(scale(pivot, -1.0)))
}

/// A part's two layers, its box shaped by `m` (which takes skin pixels to the world).
fn emit(part: &Part, big: u16, m: &Affine, base: Vertex, out: &mut MeshData) {
    let size = [part.hi[0] - part.lo[0], part.hi[1] - part.lo[1], part.hi[2] - part.lo[2]].map(f32::round);
    for (uv, g) in [(part.uv, 0.0), (part.over, part.grow)] {
        out.cuboid(part.lo.map(|v| v - g), part.hi.map(|v| v + g), &unwrap(big, uv, size), base, m);
    }
}

fn skin_vertex(p: &Player) -> Vertex {
    let [a, b, c, _] = p.light;
    Vertex { overlay: NONE, flags: flag::BIG, tint: p.tint, light: [a, b, c, p.glow], ..Vertex::default() }
}

/// A player: six parts, each its box and its outer layer, in his skin, posed and turned.
pub fn player(p: &Player, out: &mut MeshData) {
    let s = p.size * PX;
    let mid = [0.0, 0.9 * p.size, 0.0];
    let world = Affine::at(p.at).then_inner(&about(mid, &Affine::euler(p.turn)));
    let hip = about([0.0, 12.0 * s, 0.0], &Affine::euler(p.pose.body));
    let poses = [p.pose.head, [0.0; 3], p.pose.arm_r, p.pose.arm_l, p.pose.leg_r, p.pose.leg_l];
    for (part, [pitch, yaw, roll]) in parts(p.slim).iter().zip(poses) {
        // (A limb's forward is a turn the other way about x, since it hangs down.)
        let pitch = if matches!(part.kind, Kind::Arm | Kind::Leg) { -pitch } else { pitch };
        let joint = about(scale(part.pivot, s), &Affine::euler([pitch, yaw, roll]));
        let upper = if part.kind == Kind::Leg { world } else { world.then_inner(&hip) };
        emit(part, p.big, &upper.then_inner(&joint).then_inner(&Affine::scale(s)), skin_vertex(p), out);
    }
}

/// His right arm as he sees it in first person: low and to the right of the view, the hand
/// toward the middle. `reach` 0 rests low, 1 stretches out toward what the eye looks at; `t`
/// (seconds) sways it with his breathing.
pub fn arm_in_view(p: &Player, eye: V3, forward: V3, up: V3, reach: f32, t: f32, out: &mut MeshData) {
    let f = norm(forward);
    let r = norm(cross(f, up));
    let u = cross(r, f);
    let k = reach.clamp(0.0, 1.0);
    let sway = (t * 1.7).sin() * 0.015;
    // (Where the hand points: forward, and in toward the middle and up while it rests.)
    let aside = add(scale(r, -0.3), scale(u, 0.35));
    let d = norm(add(add(scale(f, 0.9), scale(aside, 1.0 - k)), scale(u, 0.05 * k)));
    let shoulder = [scale(r, 0.5 - 0.15 * k), scale(u, -0.55 + 0.2 * k + sway), scale(f, 0.1), scale(d, 0.3 * k)].into_iter().fold(eye, add);
    let x = scale(norm(sub(r, scale(d, dot(r, d)))), -1.0);
    let y = scale(d, -1.0);
    let s = p.size * PX;
    let arm = &parts(p.slim)[2];
    let top = [(arm.lo[0] + arm.hi[0]) / 2.0, arm.hi[1], 0.0];
    let m = Affine { m: [scale(x, s), scale(y, s), scale(cross(x, y), s)], t: shoulder }.then_inner(&Affine::at(scale(top, -1.0)));
    emit(arm, p.big, &m, skin_vertex(p), out);
}

// -------------------------------------------------------------------------------- wings ----

/// The fairy's wings.
#[derive(Clone, Copy, Debug)]
pub struct Wings {
    /// Where they hinge, between the shoulder blades.
    pub at: V3,
    /// Pitch, yaw and roll of the wings about `at`, as a body's (yaw 0: the back faces -z).
    pub turn: V3,
    /// Tip to tip when open, in blocks.
    pub span: f32,
    /// 0 folded behind the back, 1 spread.
    pub open: f32,
    /// Beat, in radians; positive swings the tips forward.
    pub flap: f32,
    /// How strongly they glow (0-255).
    pub glow: u8,
}

const GLASS: [&str; 7] = ["pink", "magenta", "purple", "light_blue", "cyan", "white", "yellow"];
const PINK: usize = 0;
const MAGENTA: usize = 1;
const PURPLE: usize = 2;
const BLUE: usize = 3;
const CYAN: usize = 4;
const WHITE: usize = 5;
const YELLOW: usize = 6;
/// Cells from the root to a forewing's tip.
const REACH: f32 = 27.0;

/// Whether a wing's cell (in cells from the root; x outward, y up) lies in the fore or hind wing.
fn in_wing(fore: bool, x: i32, y: i32) -> bool {
    let (cx, cy, rx, ry) = if fore { (13.0, 10.0, 13.5, 11.5) } else { (10.0, -9.0, 10.0, 9.5) };
    let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
    // (The outline's scallops: the limit swells and ebbs seven times round.)
    x >= 0 && (dx / rx).powi(2) + (dy / ry).powi(2) <= 1.0 + 0.12 * (7.0 * dy.atan2(dx)).sin()
}

/// Whether a cell is in a wing, or on the root's side of it.
fn shut(x: i32, y: i32) -> bool {
    x < 0 || in_wing(true, x, y) || in_wing(false, x, y)
}

/// A wing cell's glass (an index into `GLASS`) and glow: white rim and veins, an eye spot, and
/// pink through purple to blue and cyan away from the root.
fn wing_glass(fore: bool, x: i32, y: i32) -> (usize, u8) {
    let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
    let rim = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| !shut(x + dx, y + dy));
    let (r, a) = (cx.hypot(cy), cy.atan2(cx));
    let veins: &[f32] = if fore { &[12.0, 38.0, 64.0] } else { &[-30.0, -60.0] };
    let vein = r > 1.0 && veins.iter().any(|d| (a - d.to_radians()).cos() > 0.0 && r * (a - d.to_radians()).sin().abs() < 0.6);
    if rim || vein {
        return (WHITE, 200);
    }
    let eye = (cx - 16.0).hypot(cy - 11.0);
    if fore && eye < 1.6 {
        return (PURPLE, 70);
    }
    if fore && (3.0..4.4).contains(&eye) {
        return (MAGENTA, 70);
    }
    let zone = r / 26.0;
    (if zone < 0.25 { PINK } else if zone < 0.45 { MAGENTA } else if zone < 0.62 { PURPLE } else if zone < 0.8 { BLUE } else { CYAN }, 70)
}

/// A butterfly's four wings as a grid of glass cells (the whole of a stained glass block's
/// texture on each), built anew each frame. `label` is a word's pixel cells (x right, y up) to
/// inlay in yellow glass across the two forewings, readable from behind.
pub fn wings(w: &Wings, tex: &dyn Textures, label: Option<&[[i32; 2]]>, out: &mut MeshData) {
    let layers = GLASS.map(|n| tex.small(&format!("block/{n}_stained_glass")));
    let c = w.span / (2.0 * REACH);
    let glow = |g: f32| (g * f32::from(w.glow) / 255.0).round() as u8;
    let base = |kind: usize, g: f32| Vertex { layer: layers[kind], overlay: NONE, flags: flag::BRIGHT | flag::NO_SHADOW, tint: [255; 4], light: [255, 255, 0, glow(g)], ..Vertex::default() };
    // (Each wing's root is the hinge; the right one is the left one mirrored.)
    let fold = (1.0 - w.open) * 1.4 - w.flap;
    let hinge = Affine::at(w.at).then_inner(&Affine::euler(w.turn));
    let mirror = Affine { m: [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: [0.0; 3] };
    let sides = [hinge.then_inner(&Affine::turn(1, fold)), hinge.then_inner(&Affine::turn(1, -fold)).then_inner(&mirror)];
    let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let cell = |m: &Affine, x: f32, y: f32, z: f32, v: Vertex, out: &mut MeshData| {
        let p = [[x, y + 1.0, z], [x + 1.0, y + 1.0, z], [x + 1.0, y, z], [x, y, z]].map(|q| m.apply(scale(q, c)));
        out.both(p, uv, v);
    };
    for fore in [true, false] {
        for y in -22..24 {
            for x in 0..28 {
                if !in_wing(fore, x, y) || !fore && in_wing(true, x, y) {
                    continue;
                }
                let (kind, g) = wing_glass(fore, x, y);
                for m in &sides {
                    cell(m, x as f32, y as f32, 0.0, base(kind, f32::from(g)), out);
                }
            }
        }
    }
    let Some(label) = label.filter(|l| !l.is_empty()) else { return };
    let (x0, x1) = (label.iter().map(|q| q[0]).min().unwrap_or(0), label.iter().map(|q| q[0]).max().unwrap_or(0));
    let (y0, y1) = (label.iter().map(|q| q[1]).min().unwrap_or(0), label.iter().map(|q| q[1]).max().unwrap_or(0));
    let (mx, my) = ((x0 + x1 + 1) as f32 / 2.0, (y0 + y1 + 1) as f32 / 2.0);
    for [lx, ly] in label {
        let dx = *lx as f32 + 0.5 - mx;
        // (Seen from behind, the word's right half lies on the character's right wing.)
        cell(&sides[usize::from(dx >= 0.0)], dx.abs() - 0.5, *ly as f32 - my + 10.0, -0.15, base(YELLOW, 255.0), out);
    }
}

// --------------------------------------------------------------------------------- items ----

/// An item as the game draws it held or dropped: a front and a back of the whole texture and a
/// strip of 1/16 along every edge between a solid pixel and a clear one, each in that pixel's
/// colour. `alpha` is the texture's 16 x 16 alpha, top row first; `m` takes item space (x right
/// and y up, 0-1, thickness 1/16 about z = 0) to the world.
pub fn item(layer: u16, alpha: &[u8], m: &Affine, base: Vertex, out: &mut MeshData) {
    let base = Vertex { layer, ..base };
    let (h, k) = (1.0 / 32.0, 1.0 / 16.0);
    let to = |p: [V3; 4]| p.map(|q| m.apply(q));
    out.face(to([[0.0, 1.0, h], [1.0, 1.0, h], [1.0, 0.0, h], [0.0, 0.0, h]]), [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], base);
    out.face(to([[1.0, 1.0, -h], [0.0, 1.0, -h], [0.0, 0.0, -h], [1.0, 0.0, -h]]), [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]], base);
    let clear = |x: i32, y: i32| !(0..16).contains(&x) || !(0..16).contains(&y) || alpha.get((y * 16 + x) as usize).is_none_or(|a| *a == 0);
    for y in 0..16 {
        for x in 0..16 {
            if clear(x, y) {
                continue;
            }
            let lo = [x as f32 * k, 1.0 - (y + 1) as f32 * k, -h];
            let hi = [(x + 1) as f32 * k, 1.0 - y as f32 * k, h];
            let texel = [(x as f32 + 0.5) / 16.0, (y as f32 + 0.5) / 16.0];
            // (East, west, up, down: the neighbours right, left, above and below.)
            for (face, (dx, dy)) in [(0, (1, 0)), (1, (-1, 0)), (2, (0, -1)), (3, (0, 1))] {
                if clear(x + dx, y + dy) {
                    out.face(to(box_faces(lo, hi)[face]), [texel; 4], base);
                }
            }
        }
    }
}

/// The points of a line hanging from `from` to `to`, `n` pieces long, its middle `droop` blocks lower.
pub fn sag(from: V3, to: V3, droop: f32, n: usize) -> Vec<V3> {
    let n = n.max(1);
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let mut p = lerp(from, to, t);
            p[1] -= droop * 4.0 * t * (1.0 - t);
            p
        })
        .collect()
}

/// A strip of `width` blocks along `points`, each piece turned to face `eye` (a fishing line,
/// glowing chain links). Its texture runs across the strip in u and along each piece in v.
pub fn ribbon(points: &[V3], width: f32, eye: V3, base: Vertex, out: &mut MeshData) {
    for seg in points.windows(2) {
        let (a, b) = (seg[0], seg[1]);
        if len(sub(b, a)) < 1e-6 {
            continue;
        }
        let (mid, half) = (lerp(a, b, 0.5), width * 0.5);
        let to_eye = sub(eye, mid);
        let side = scale(norm(cross(sub(b, a), to_eye)), half);
        let mut p = [add(a, side), add(b, side), sub(b, side), sub(a, side)];
        let mut uv = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
        // (Clockwise as the eye sees it: turned the other way round if it came out so.)
        if dot(cross(sub(p[3], p[0]), sub(p[1], p[0])), to_eye) < 0.0 {
            p = [p[1], p[0], p[3], p[2]];
            uv = [uv[1], uv[0], uv[3], uv[2]];
        }
        out.face(p, uv, base);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skin(slim: bool) -> Player {
        Player { big: 7, slim, at: [0.0; 3], turn: [0.0; 3], size: 1.0, pose: Pose::STAND, light: LIT, tint: [255; 4], glow: 0 }
    }

    fn built(p: &Player) -> MeshData {
        let mut m = MeshData::default();
        player(p, &mut m);
        m
    }

    /// The four corners of the face whose top left corner shows skin pixel (u, v).
    fn quad_at(m: &MeshData, u: f32, v: f32) -> Vec<Vertex> {
        let found = m.verts.chunks(4).find(|q| (q[0].uv[0] * 64.0 - u).abs() < 1e-3 && (q[0].uv[1] * 64.0 - v).abs() < 1e-3);
        found.expect("a face at that place in the skin").to_vec()
    }

    fn span(q: &[Vertex], axis: usize) -> f32 {
        let at = q.iter().map(|v| v.pos[axis]);
        at.clone().fold(f32::MIN, f32::max) - at.fold(f32::MAX, f32::min)
    }

    #[test]
    fn the_heads_front_face_looks_south_and_shows_pixels_8_to_16() {
        let m = built(&skin(false));
        let q = quad_at(&m, 8.0, 8.0);
        assert!(q.iter().all(|v| (v.pos[2] - 4.0 * PX).abs() < 1e-5 && v.normal == [0, 0, 127]));
        let (u1, v1) = (q[2].uv[0] * 64.0, q[2].uv[1] * 64.0);
        assert!((u1 - 16.0).abs() < 1e-3 && (v1 - 16.0).abs() < 1e-3);
        assert!(q.iter().all(|v| v.flags & flag::BIG != 0));
        // (Its left edge is the character's right: -x.)
        assert!(q[0].pos[0] < q[1].pos[0]);
    }

    #[test]
    fn the_hat_is_half_a_pixel_bigger_than_the_head() {
        let m = built(&skin(false));
        let (head, hat) = (quad_at(&m, 8.0, 8.0), quad_at(&m, 40.0, 8.0));
        assert!((span(&hat, 0) - span(&head, 0) - 1.0 * PX).abs() < 1e-5, "half a pixel each side");
        assert!((hat[0].pos[2] - head[0].pos[2] - 0.5 * PX).abs() < 1e-5);
    }

    #[test]
    fn slim_arms_are_three_pixels_wide_and_classic_ones_four() {
        let width = |slim| span(&quad_at(&built(&skin(slim)), 44.0, 16.0), 0);
        assert!((width(true) - 3.0 * PX).abs() < 1e-5);
        assert!((width(false) - 4.0 * PX).abs() < 1e-5);
    }

    #[test]
    fn a_turned_arm_keeps_its_shoulder_where_it_was() {
        let rest = built(&skin(false));
        let mut p = skin(false);
        p.pose.arm_r = [1.0, 0.3, -0.4];
        let moved = built(&p);
        let pivot = [-5.0 * PX, 22.0 * PX, 0.0];
        let mut any = false;
        for (a, b) in rest.verts.iter().zip(&moved.verts) {
            assert!((len(sub(a.pos, pivot)) - len(sub(b.pos, pivot))).abs() < 1e-5);
            any |= len(sub(a.pos, b.pos)) > 0.05;
        }
        assert!(any, "the arm did move");
    }

    #[test]
    fn he_stands_one_point_eight_seven_five_blocks_tall_and_size_scales_him() {
        let top = |p: &Player| quad_at(&built(p), 8.0, 0.0)[0].pos[1];
        assert!((top(&skin(false)) - 1.875).abs() < 1e-5);
        let mut big = skin(false);
        big.size = 2.0;
        big.at = [3.0, 1.0, 0.0];
        assert!((top(&big) - (1.0 + 3.75)).abs() < 1e-4);
    }

    #[test]
    fn a_body_turned_about_its_middle_keeps_its_middle() {
        let mut p = skin(false);
        p.turn = [0.0, std::f32::consts::PI, 0.0];
        let q = quad_at(&built(&p), 8.0, 8.0);
        assert!(q.iter().all(|v| v.pos[2] < -3.0 * PX), "turned about, the face looks north");
    }

    #[test]
    fn walking_swings_the_arm_against_the_leg_and_mixing_goes_between() {
        let w = Pose::walk(1.0);
        assert!(w.arm_r[0] * w.leg_r[0] < 0.0 && w.leg_r[0] == -w.leg_l[0]);
        let m = Pose::mix(&Pose::STAND, &Pose::reach(1.0), 0.5);
        assert!((m.arm_r[0] - FRAC_PI_2 / 2.0).abs() < 1e-6);
        assert_eq!(Pose::mix(&Pose::lie(), &Pose::sit(), 0.0), Pose::lie());
    }

    #[test]
    fn the_arm_in_view_lies_ahead_to_the_right_and_below_the_eye() {
        let (eye, f, up) = ([1.0, 2.0, 3.0], [0.3, 0.1, 1.0], [0.0, 1.0, 0.0]);
        let (f, r) = (norm(f), norm(cross(norm(f), up)));
        let u = cross(r, f);
        for reach in [0.0, 0.5, 1.0] {
            let mut m = MeshData::default();
            arm_in_view(&skin(true), eye, f, up, reach, 0.4, &mut m);
            assert!(!m.is_empty());
            for v in &m.verts {
                let d = sub(v.pos, eye);
                assert!(dot(d, f) > 0.0 && dot(d, r) > 0.0 && dot(d, u) < 0.0, "reach {reach}: {d:?}");
            }
        }
    }

    fn glass_names(tex: &Named) -> std::collections::HashSet<u16> {
        tex.0.lock().unwrap().iter().filter(|(n, _)| n.ends_with("_stained_glass")).map(|(_, l)| *l).collect()
    }

    fn fairy(open: f32) -> Wings {
        Wings { at: [0.0, 1.4, -0.1], turn: [0.0; 3], span: 3.0, open, flap: 0.0, glow: 255 }
    }

    #[test]
    fn wings_make_hundreds_of_glass_cells_and_a_label_adds_its_own() {
        let tex = Named::default();
        let mut m = MeshData::default();
        wings(&fairy(1.0), &tex, None, &mut m);
        let cells = m.verts.len() / 8;
        assert!(cells > 600, "{cells} cells");
        let glass = glass_names(&tex);
        assert!(m.verts.iter().all(|v| glass.contains(&v.layer) && v.flags == flag::BRIGHT | flag::NO_SHADOW));
        assert!(m.verts.iter().any(|v| v.light[3] == 200) && m.verts.iter().any(|v| v.light[3] == 70));
        let mut with = MeshData::default();
        wings(&fairy(1.0), &tex, Some(&[[0, 0], [1, 0], [2, 0], [5, 3]]), &mut with);
        assert_eq!(with.verts.len() / 8, cells + 4);
        assert!(with.verts.iter().skip(m.verts.len()).all(|v| v.light[3] == 255));
        let mut dim = MeshData::default();
        wings(&Wings { glow: 0, ..fairy(1.0) }, &tex, None, &mut dim);
        assert!(dim.verts.iter().all(|v| v.light[3] == 0));
    }

    #[test]
    fn open_wings_span_the_span_and_folded_ones_lie_behind_the_back() {
        let tex = Named::default();
        let (mut open, mut shut) = (MeshData::default(), MeshData::default());
        wings(&fairy(1.0), &tex, None, &mut open);
        wings(&fairy(0.0), &tex, None, &mut shut);
        let reach = |m: &MeshData| m.verts.iter().map(|v| v.pos[0].abs()).fold(0.0, f32::max);
        assert!(reach(&open) <= 1.5 + 1e-3 && reach(&open) > 1.35, "{}", reach(&open));
        assert!(reach(&shut) < 0.5);
        assert!(shut.verts.iter().all(|v| v.pos[2] <= -0.1 + 1e-4));
    }

    #[test]
    fn one_opaque_pixel_is_two_big_faces_and_four_edge_strips() {
        let mut alpha = [0u8; 256];
        alpha[3 * 16 + 5] = 255;
        let mut m = MeshData::default();
        item(9, &alpha, &Affine::ID, Vertex::default(), &mut m);
        assert_eq!(m.idx.len() / 6, 6);
        assert!(m.verts.iter().all(|v| v.layer == 9));
        // (The strip above the pixel is lit as an upward face.)
        assert!(m.verts.iter().any(|v| v.normal == [0, 127, 0]));
        let mut full = MeshData::default();
        item(9, &[255; 256], &Affine::ID, Vertex::default(), &mut full);
        assert_eq!(full.idx.len() / 6, 2 + 4 * 16);
        let mut none = MeshData::default();
        item(9, &[0; 256], &Affine::ID, Vertex::default(), &mut none);
        assert_eq!(none.idx.len() / 6, 2);
    }

    #[test]
    fn a_line_sags_in_the_middle_and_keeps_its_ends() {
        let line = sag([0.0, 5.0, 0.0], [4.0, 5.0, 0.0], 1.0, 8);
        assert_eq!(line.len(), 9);
        assert_eq!((line[0], line[8]), ([0.0, 5.0, 0.0], [4.0, 5.0, 0.0]));
        assert!((line[4][1] - 4.0).abs() < 1e-6);
    }

    #[test]
    fn a_ribbon_faces_the_eye_from_any_side() {
        let line = sag([0.0, 3.0, 0.0], [3.0, 2.0, 1.0], 0.5, 6);
        for eye in [[1.0, 2.0, 9.0], [1.0, 2.0, -9.0], [-8.0, 6.0, 0.5]] {
            let mut m = MeshData::default();
            ribbon(&line, 0.05, eye, Vertex::default(), &mut m);
            assert_eq!(m.idx.len() / 6, 6);
            for v in &m.verts {
                assert!(dot(v.normal.map(f32::from), sub(eye, v.pos)) > 0.0);
            }
        }
        let mut dot_line = MeshData::default();
        ribbon(&[[0.0; 3], [0.0; 3]], 0.1, [0.0, 0.0, 5.0], Vertex::default(), &mut dot_line);
        assert!(dot_line.is_empty());
    }
}
