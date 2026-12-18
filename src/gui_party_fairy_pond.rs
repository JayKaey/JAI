//! Fairy's film: the silver pond that mirrors her, the words of light, his hand; the chorus's last words.

use super::*;

/// The silver pond under its moon: a clear night sky, the moon high ahead and the haze of the far shore.
const SILVER_NIGHT: Air = Air { sky: [[2, 6, 18], [30, 46, 78]], haze: [34, 50, 78], fades: [40.0, 160.0], light: [0.72, 0.82, 1.0], stars: true, moon: true };
/// Water that holds the moon: a dark silver for the sky to shine in.
const SILVER_WATER: Block = made([86, 108, 148], 0.03, Pattern::Water);
/// The forest under the moon of the echo.
const MOONLIT: Air = Air { sky: [[2, 6, 16], [20, 38, 52]], haze: [12, 24, 34], fades: [16.0, 110.0], light: [0.5, 0.62, 0.84], stars: true, moon: true };
/// Moss, dark and short, over the pond's banks.
const MOSS: Block = made([30, 64, 38], 0.24, Pattern::Fine);
/// A stone of the fence word: bright white stone with moss growing over its top and down its sides.
const WHITE_MOSS: Block = Block { top: [64, 128, 48], side: [236, 240, 228], low: [196, 200, 188], rim: Some([58, 120, 44]), grain: 0.12, pattern: Pattern::Cut, lit: false };
/// The cap of a glowing mushroom of the banks.
const BLUE_CAP: [(u8, [u8; 4]); 3] = [(b'b', [120, 220, 255, 255]), (b'w', [230, 252, 255, 255]), (b's', [170, 210, 220, 255])];

/// The wood about the pond as the eye at `eye` sees it at `t`: moss and the black water behind the
/// words, great oaks with vines, lanterns and glowing mushrooms in them, grass, fireflies.
fn wood(w: &mut World, eye: V3, t: f32, fire: V3) {
    let pond = |x: i32, z: i32| in_pond(x, z, true);
    w.floor([-80.0, 80.0], [-30.0, 90.0], 0.0, eye, &|x, z| Some(if pond(x, z) { NIGHT_WATER } else { MOSS }));
    for (k, (x, z)) in [(-17, 4), (15, 8), (-34, 20), (30, 22), (-4, 38), (-12, -6), (13, -3)].into_iter().enumerate() {
        oak(w, [x, 0, z], k + 3);
    }
    // (A roof of leaves over it all, ragged, with vines and lanterns hanging from it.)
    for k in 0..48 {
        let (x, z) = (-45.0 + 90.0 * rnd(k, 450), -6.0 + 50.0 * rnd(k, 451));
        let (wide, y) = (6.0 + 8.0 * rnd(k, 452), 13.0 + 8.0 * rnd(k, 453));
        w.boxed([x, y, z], [wide, 2.0 + 2.0 * rnd(k, 454), wide], NIGHT_LEAF, false);
        if k % 3 == 0 {
            let long = 2.0 + 5.0 * rnd(k, 455);
            w.boxed([x + 1.0, y - long, z + 1.0], [0.2, long, 0.2], VINE, false);
            w.boxed([x + 0.9, y - long - 0.7, z + 0.9], [0.4, 0.6, 0.4], LANTERN, false);
            w.glows.push(([x + 1.1, y - long - 0.4, z + 1.1], 6.0, [255, 180, 80], 0.2));
        }
    }
    // (Lanterns and fireflies hung in the crowns: little lights, a few of them lighting the leaves.)
    for k in 0..60 {
        let p = [(rnd(k, 401) - 0.5) * 80.0, 8.0 + 10.0 * rnd(k, 402), -14.0 + 50.0 * rnd(k, 403)];
        let warm = if k % 4 == 0 { [255, 224, 140] } else { [255, 170, 70] };
        w.speck(p, 0.22 + 0.16 * rnd(k, 404), warm, 0.55 + 0.4 * (t * (0.8 + rnd(k, 405)) + k as f32).sin().abs(), true);
        if k % 9 == 0 {
            w.glows.push((p, 7.0, [255, 160, 60], 0.22));
        }
    }
    for (x, z, n) in scatter([-36.0, 36.0], [-14.0, 36.0], 4.0, 77) {
        if pond(x as i32, z as i32) {
            continue;
        }
        if n % 5 == 0 {
            w.sprite([x, 0.0, z], 0.2, &GLOW_SHROOM, &BLUE_CAP);
            w.glows.push(([x, 0.6, z], 3.0, [90, 190, 255], 0.14));
        } else {
            for b in 0..4 {
                w.boxed([x + 0.25 * b as f32, 0.0, z + 0.1 * (b % 2) as f32], [0.14, 0.5 + 0.7 * rnd(n + b, 410), 0.14], NIGHT_LEAF, false);
            }
        }
    }
    sparks(w, fire, t, 26, 6.0);
    fireflies(w, eye, t, [255, 236, 150], &|x, z| Some(if pond(x as i32, z as i32) { 0.3 } else { 0.1 }));
}

/// Whether the ground at (`x`, `z`) is water: the far pond, and the near one too when `near`.
fn in_pond(x: i32, z: i32, near: bool) -> bool {
    let (dx, dz) = (x as f32 / 30.0, (z as f32 - 17.0) / 10.0);
    dx * dx + dz * dz < 1.0 || near && (x as f32 / 9.0).powi(2) + ((z as f32 + 4.0) / 4.0).powi(2) < 1.0
}

/// Rings spreading on the water about `at`.
fn ripples(w: &mut World, at: V3, t: f32) {
    for k in 0..3 {
        let s = (t * 0.5 + k as f32 / 3.0).fract();
        let r = 0.4 + 3.0 * s;
        for j in 0..14 {
            let a = j as f32 / 14.0 * TAU;
            w.speck(add(at, [r * a.cos(), 0.05, r * a.sin() * 0.7]), 0.12, [190, 230, 255], 0.7 * (1.0 - s), true);
        }
    }
}

/// A dark wave over the picture that thins out and goes: the shot dissolving into place (`s` is the
/// time since the dissolve began, over 1 s).
fn dissolve(cx: &mut Cx, s: f32, colour: Color32) {
    if !(0.0..1.0).contains(&s) {
        return;
    }
    let (r, t, fade) = (Rect::from_center_size(cx.mid, cx.half * 2.0 * cx.u).expand(40.0 * cx.u), cx.t, cx.fade);
    cx.out.net(2, 30, &|x, y| {
        let wave = 0.5 + 0.5 * (y * 17.0 + t * 9.0 + 3.0 * (x * 2.0 + y * 5.0).sin()).sin();
        (pos2(mix(r.left(), r.right(), x), mix(r.top(), r.bottom(), y)), holo::a(colour, ((1.0 - s) * 1.6 - 0.6 + 0.6 * wave * (1.0 - s)).clamp(0.0, 1.0) * fade))
    });
}

/// His own right arm as a first-person game shows it: his sleeve and hand coming in from the
/// lower right of the eye, reaching `reach` (0-1) toward the middle, swaying a little.
fn first_person_arm(w: &mut World, eye: &Eye, reach: f32, t: f32) {
    if reach <= 0.0 {
        return;
    }
    let sway = (t * 1.7).sin() * 0.12;
    // (The hand ends the arm up and to the left; the shoulder lies below the screen's foot.)
    let hand = add(add(add(eye.at, times(eye.right, mix(6.0, 1.7, reach))), times(eye.up, mix(-6.4, -1.5, reach) + sway)), times(eye.ahead, 6.0));
    let way = unit(add(add(times(eye.ahead, 0.6), times(eye.right, -0.6)), times(eye.up, 0.8)));
    let side = unit(cross(way, eye.up));
    let up = cross(side, way);
    // (Three pixels across for four deep.)
    let (thick, long) = (1.7, 4.0);
    let at = sub(sub(hand, times(side, thick * 0.375)), times(up, thick / 2.0));
    part(w, Who::Boy, 2, at, [times(side, thick * 0.75), times(way, -long), times(up, thick)], 1.0);
}

/// The silver pond of the words' shot: a still water from just before the eye to the far shore,
/// reeds and a hedge with white blossoms on the near bank, oaks black against the sky across the
/// water, lily pads, mist drifting low and fireflies, all kept where they are in the world.
fn mirror_pond(w: &mut World, eye: V3, t: f32) {
    w.floor([-96.0, 96.0], [-30.0, 100.0], 0.0, eye, &|_, z| Some(if z < -14 { MOSS } else { SILVER_WATER }));
    w.sun = Some([0.1, 0.36, 0.92]);
    for (k, (x, z)) in [(-60, 52), (-38, 66), (-16, 58), (6, 72), (26, 60), (48, 70), (70, 54), (-76, 36), (84, 40)].into_iter().enumerate() {
        oak(w, [x, 0, z], k + 3);
    }
    // (A hedge with white blossoms along the bank, and reeds standing in the shallows, a few with
    // a seed head.)
    for k in 0..16 {
        let (x, high) = (-17.0 + 2.2 * k as f32, 0.3 + 0.5 * rnd(k, 472));
        w.boxed([x, 0.0, -17.5 + 0.5 * rnd(k, 473)], [2.3, high, 1.4], HEDGE, false);
        for j in 0..3 {
            w.speck([x + 2.0 * rnd(k * 3 + j, 474), high + 0.05, -17.5 + 1.2 * rnd(k * 3 + j, 475)], 0.14, [250, 250, 244], 1.0, false);
        }
    }
    for (x, z, n) in scatter([-40.0, 40.0], [-9.0, 16.0], 2.2, 481).filter(|(x, _, n)| n % 3 != 0 && x.abs() > 14.0) {
        let high = 1.2 + 2.0 * rnd(n, 482);
        w.boxed([x + 0.1 * (t * 0.8 + n as f32).sin(), 0.0, z], [0.14, high, 0.14], NIGHT_LEAF, false);
        if n % 4 == 0 {
            w.boxed([x - 0.05, high, z - 0.05], [0.24, 0.5, 0.24], BARK, false);
        }
    }
    // (Lily pads on the water, a few in flower.)
    for (x, z, n) in scatter([-30.0, 30.0], [-6.0, 40.0], 3.6, 483).filter(|(_, _, n)| n % 2 == 0) {
        let r = 0.8 + 0.8 * rnd(n, 484);
        w.boxed([x - r / 2.0, 0.02, z - r / 2.0], [r, 0.08, r], LEAF, false);
        if n % 5 == 0 {
            w.speck([x, 0.25, z], 0.3, [255, 220, 236], 1.0, true);
            w.glows.push(([x, 0.5, z], 2.2, [255, 210, 230], 0.1));
        }
    }
    // (Mist: wisps lying on the water, each at home in a square of the world and drifting along
    // the wind; they thin out toward the edge of the area.)
    for (x, z, n) in scatter([eye[0] - 70.0, eye[0] + 70.0], [-6.0, 70.0], 7.0, 485) {
        let drift = (t * 0.25 + 9.0 * rnd(n, 486)).sin() * 3.0;
        let edge = (1.0 - smooth((x - eye[0]).abs() / 70.0)) * (1.0 - smooth((z - 40.0).abs() / 30.0));
        w.speck([x + drift, 0.5 + 0.5 * rnd(n, 487), z], 5.0 + 3.0 * rnd(n, 488), [150, 175, 205], 0.12 * edge, false);
    }
}

/// The pond at night, the words of light and his hand: the silver pond holding the moon, her
/// only in the water's mirror (the fourth word's white stones stand on it), a heart bursting into
/// petals (the second and third words), then the rest in glowing pixels while her image goes into
/// light and his arm reaches toward the water. Held at the song's end it is the last picture: the
/// words, the stones and the fireflies, her image gone.
pub(super) fn real(cx: &mut Cx, now: &Now) {
    const N: usize = 8;
    let t = now.t;
    let (shot, _) = now.shot(&[0, 3, 4], N);
    let lt = now.since(0, N).max(0.0);
    // (The camera stands low on the bank and pushes in slowly, then drifts for as long as the picture is held.)
    let drift = smooth(lt / 16.0);
    let eye = Eye::new(cx, [0.9 - 1.6 * drift + 0.4 * (t * 0.3).sin(), 1.7 + 0.3 * drift, -16.0 + 2.4 * (lt / 6.0).min(1.0) + 0.5 * drift], [0.0, 3.2 + 0.3 * (t * 0.23).sin(), 20.0], 0.01 * (t * 0.4).sin());
    let mut w = World::default();
    mirror_pond(&mut w, eye.at, t);
    fireflies(&mut w, eye.at, t, [255, 240, 170], &|_, _| Some(0.4));

    // The fourth word in white stone and moss, a fence across the scene (it stays while the rest is sung).
    let moss = cut(now.text(3, N));
    let s = now.since(3, N);
    let scale = 0.8;
    if s >= 0.0 {
        let drop = |x: i32| s - 0.16 * (x as f32 / moss.wide + 0.5);
        let lay = |[x, _]: [i32; 2]| ([0.0, 6.0 * (1.0 - spring(drop(x), 0.3, 0.7)), 0.0], smooth(drop(x) / 0.06));
        w.cells(&moss.cells, [0.0, 0.3, 6.0], [[scale, 0.0, 0.0], [0.0, scale, 0.0], [0.0, 0.0, scale]], 1.0, &|_| WHITE_MOSS, &lay);
        w.glows.push(([0.0, 3.0, 4.0], 14.0, [200, 225, 255], 0.14));
    }

    // Her, only as the water mirrors her: floating over the pond she is not seen, just her image
    // head down below the face of the water, faint, going into light when the last words come.
    let gone = if shot >= 2 { now.since(4, N) / 1.4 } else { 0.0 };
    let (hover, size) = (1.8 + 0.2 * (t * 1.1).sin(), 3.0);
    let her = [0.0, hover, 8.0];
    if gone < 0.45 {
        let first = w.cubes.len();
        figure(&mut w, Who::Girl, [0.0, -hover - 32.0 * size * PX, 8.0], [0.08 * (t * 0.9).sin(), 0.0, PI], size, &Pose::stand(t), 0.7);
        for cube in &mut w.cubes[first..] {
            cube.alpha = 0.7 * (1.0 - gone / 0.45);
        }
    }
    ripples(&mut w, [0.0, 0.0, 8.0], t);
    w.glows.push((add(her, [0.0, -2.0 * hover, 0.0]), 9.0 + 6.0 * gone.clamp(0.0, 1.0), [200, 215, 255], 0.14 + 0.12 * (gone * (3.0 - 3.0 * gone)).clamp(0.0, 1.0) * (1.0 - smooth((gone - 0.5) / 0.5))));
    // (Her image breaks into white sparks that rise out of the water.)
    if gone >= 0.45 {
        for k in 0..60 {
            let s = (gone - 0.45) * 1.4;
            let p = add([0.0, -hover - 2.6, 8.0], [(rnd(k, 460) - 0.5) * 1.8, 3.8 * rnd(k, 461) - 1.9 + 2.6 * s * (0.4 + rnd(k, 462)) * 2.0, (rnd(k, 463) - 0.5) * 0.5]);
            w.speck(p, 0.1 + 0.1 * rnd(k, 464), [255, 245, 250], (1.0 - s).clamp(0.0, 1.0), true);
        }
    }

    // The heart rises beside her with the second word and bursts into petals with the third.
    let (beat, burst) = (now.since(1, N), now.since(2, N));
    let heart_at = [3.2, 2.6 + 0.15 * (t * 3.0).sin(), 8.0];
    if beat >= 0.0 && burst < 0.0 {
        heart(&mut w, heart_at, 0.11 * spring(beat, 0.4, 0.6), 1.0);
    }
    if (0.0..2.0).contains(&burst) {
        let out = smooth(burst / 1.6);
        for k in 0..70 {
            let (a, b) = (rnd(k, 420) * TAU, (rnd(k, 421) - 0.5) * 2.4);
            let r = (0.6 + 4.5 * rnd(k, 422)) * out;
            let p = add(heart_at, [r * a.cos() * b.cos(), r * b.sin() - 1.6 * out * out, r * a.sin() * 0.5]);
            w.speck(p, 0.2, if k % 3 == 0 { [255, 210, 224] } else { [255, 90, 130] }, 1.0 - out, true);
        }
    }

    // His arm comes in from the lower right as the pixel words begin, reaches up, and leaves.
    let reach = if shot >= 2 { smooth((now.since(4, N) + 0.1) / 0.6) * (1.0 - smooth((now.since(4, N) - 1.9) / 0.6)) } else { 0.0 };
    first_person_arm(&mut w, &eye, reach, t);

    draw(cx, &w, &eye, &SILVER_NIGHT, &STILL_WORLD);
    vignette(cx, 0.75);

    // The rest: small white pixel letters, glowing, a word to a line, stacked in the middle.
    for k in (4..N).filter(|k| now.since(*k, N) >= 0.0 && shot >= 2) {
        let s = now.since(k, N);
        let line = (k - 4) as f32;
        let on = smooth(s / 0.14) * cx.fade;
        let at = vec2(-6.0 + 2.0 * (t * 0.5 + line).sin(), -310.0 + 114.0 * line + 6.0 * (1.0 - spring(s, 0.3, 0.7)));
        let word = now.text(k, N);
        let flash = 1.0 - smooth(s / 0.5);
        let wide = cx.out.mark();
        pixel_word(cx, word, at, 14.0, &|_, _| holo::a(Color32::from_rgb(210, 230, 255), (0.55 + 0.3 * flash) * on));
        cx.out.soften(wide, 34.0 * cx.u);
        let near = cx.out.mark();
        pixel_word(cx, word, at, 14.0, &|_, _| holo::a(Color32::from_rgb(235, 245, 255), 0.8 * on));
        cx.out.soften(near, 11.0 * cx.u);
        pixel_word(cx, word, at, 14.0, &|_, _| holo::a(Color32::WHITE, (0.88 + 0.12 * flash) * on));
    }
    dissolve(cx, now.since(0, N) + 0.35, Color32::from_rgb(2, 6, 6));
}

/// The pond under the moon of the echo: lily pads and a lily or two on the water, big glowing
/// mushrooms on the near bank, the moon's glitter on the water where it lies from `eye`.
fn pondside(w: &mut World, eye: V3, t: f32) {
    for k in 0..34 {
        let (x, z) = (-16.0 + 32.0 * rnd(k, 480), 8.0 + 18.0 * rnd(k, 481));
        if in_pond(x as i32, z as i32, false) {
            let r = 0.8 + 0.8 * rnd(k, 482);
            w.boxed([x - r / 2.0, 0.02, z - r / 2.0], [r, 0.08, r], LEAF, false);
            if k % 5 == 0 {
                w.speck([x, 0.25, z], 0.3, [255, 190, 220], 1.0, true);
                w.glows.push(([x, 0.4, z], 2.0, [255, 190, 220], 0.12));
            }
        }
    }
    for (x, z, n) in scatter([-12.0, 12.0], [-2.0, 7.0], 3.0, 78) {
        if n % 2 == 0 {
            w.sprite([x, 0.0, z], 0.5, &GLOW_SHROOM, &BLUE_CAP);
            w.glows.push(([x, 0.9, z], 4.5, [90, 200, 255], 0.3));
        }
    }
    // (The moon's road: glints strewn along the water where it mirrors the moon, wavering.)
    let s = eye[1] / 0.18;
    let road = [eye[0] + 0.45 * s, 0.05, eye[2] + s];
    for k in 0..40 {
        let along = (rnd(k, 483) - 0.5) * 12.0;
        let p = [road[0] + 0.45 * along + (rnd(k, 484) - 0.5) * (2.0 + 0.15 * along.abs()), 0.06, road[2] + along];
        if in_pond(p[0] as i32, p[2] as i32, false) {
            w.speck(p, 0.2 + 0.25 * rnd(k, 485), [215, 232, 255], (0.3 + 0.7 * (t * (1.0 + rnd(k, 486) * 2.0) + k as f32).sin().abs()) * (1.0 - along.abs() / 7.0), true);
        }
    }
}

/// The chorus's tag lines: night by the pond under the moon, the boy and her (winged) floating
/// near over the water, fireflies about them; each of the line's three words rises as a firefly of
/// letters, in warm light. The camera, the colour and the letters change with the line.
pub(super) fn echo(cx: &mut Cx, now: &Now) {
    const N: usize = 3;
    let t = now.t;
    let v = now.line % 3;
    let lt = now.since(0, N).max(0.0);
    let dir = if now.line % 2 == 0 { 1.0 } else { -1.0 };
    let tone = [[255, 208, 110], [226, 255, 160], [255, 186, 150]][v];
    let a = dir * (0.5 + 0.1 * lt);
    let pair = [0.0, 3.8 + 0.3 * (t * 1.2).sin(), 13.0];
    let eye = Eye::new(cx, add(pair, [6.5 * a.sin() * (1.0 + 0.25 * v as f32), -1.5 + 1.3 * v as f32 + 0.3 * lt, -6.5 * a.cos() + 0.5 * lt]), add(pair, [0.0, 1.4, 0.0]), 0.03 * dir * (t * 0.4).sin());
    let mut w = World::default();
    wood(&mut w, eye.at, t, pair);
    pondside(&mut w, eye.at, t);
    let float = |k: f32| 0.3 * (t * 1.3 + k).sin();
    figure(&mut w, Who::Boy, add(pair, [-1.3, float(0.0) - 1.4, 0.0]), [yaw_to([1.0, 0.0, -0.5]), 0.0, 0.0], 1.7, &Pose::fly(t), 1.0);
    winged(&mut w, add(pair, [1.4, float(2.0) - 1.0, 0.0]), yaw_to([-1.0, 0.0, -0.5]), t, 1.7);
    w.glows.push((pair, 9.0, tone, 0.1));
    ripples(&mut w, [0.0, 0.0, 12.0], t);
    w.sun = Some([0.25, 0.4, 0.88]);
    draw(cx, &w, &eye, &MOONLIT, &STILL_WORLD);
    vignette(cx, 0.6);

    // The words: each rises from the water as a firefly, wavering, and goes out above.
    let (warm, face) = (Color32::from_rgb(tone[0], tone[1], tone[2]), [Face::Serif, Face::Brush, Face::Bold][v]);
    for k in 0..N {
        let s = now.since(k, N);
        if !(0.0..3.2).contains(&s) {
            continue;
        }
        let alpha = smooth(s / 0.3) * (1.0 - smooth((s - 2.2) / 1.0));
        let at = vec2((k as f32 - 1.0) * 330.0 + 40.0 * (s * 1.7 + k as f32).sin(), 250.0 - 110.0 * s + 14.0 * (s * 5.0 + k as f32 * 2.0).sin() - 40.0 * (v as f32 - 1.0));
        let flicker = 0.85 + 0.15 * (t * 7.0 + 2.0 * k as f32).sin();
        let mark = cx.out.mark();
        painted(cx, face, now.text(k, N), at, 140.0, 0.0, move |_| holo::a(warm, alpha * 0.8));
        cx.out.soften(mark, 60.0 * cx.u);
        glowing(cx, face, now.text(k, N), at, 130.0, holo::a(holo::mix(Color32::WHITE, warm, 0.25), alpha * 0.97 * flicker), holo::a(warm, alpha * 0.8));
        let sparks = cx.out.mark();
        for j in 0..14 {
            let d = vec2(rnd(j + 14 * k, 440) - 0.5, rnd(j + 14 * k, 441) - 0.5) * vec2(440.0, 190.0) + 18.0 * vec2((s * 1.3 + j as f32).sin(), (s * 1.7 + 2.0 * j as f32).cos());
            let p = screen(cx, at + d + vec2(0.0, -20.0 * s));
            cx.out.quad(square(p, (1.6 + 2.0 * rnd(j, 442)) * cx.u), holo::a(Color32::from_rgb(255, 240, 190), alpha * (0.3 + 0.7 * (s * 6.0 + j as f32).sin().abs()) * cx.fade));
        }
        cx.out.soften(sparks, 7.0 * cx.u);
    }
}
