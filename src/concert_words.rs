//! How the words of Sir's twelve songs of 2026-12-24 look: each set's own letters, and what the
//! sung word does. Where a word stands is the concerts' layout (`concert_type`).
use super::*;
use acts::{Carried, To};
use std::rc::Rc;

/// A word as it stands now: its letters, its middle (units), its size, half its width and how far
/// it reaches up and down (ems), how wide a side of it is seen (a card that turns), which word of
/// the song it is, whether it is being sung, how far (0-1) and since when, and how its letters
/// carry what lies on them.
struct Word<'a> {
    name: &'a str,
    face: Face,
    text: Rc<Text>,
    at: Vec2,
    size: f32,
    wide: f32,
    half: f32,
    up: f32,
    down: f32,
    own: Option<usize>,
    /// The same while its letters move.
    moves: Option<usize>,
    j: usize,
    hot: bool,
    past: bool,
    towards: f32,
    since: f32,
    carried: Carried,
}

type Each<'a> = &'a dyn Fn(Letter, Vec2) -> Option<Pose>;
type On<'a> = &'a dyn Fn(Vec2) -> Option<Pos2>;

pub(super) fn print(cx: &mut Cx, set: Concert, name: &str, face: Face, at: Vec2, size: f32, word: Option<(usize, bool)>) {
    let text = text(face, name);
    let [up, down] = text.reach();
    let (own, hot) = (word.map(|w| w.0), word.is_none_or(|w| w.1));
    let timed = own.map(|j| &cx.score.words[j]);
    let since = timed.map_or(9., |w| cx.t - w.from);
    let towards = timed.map_or(1., |w| (since / (w.to - w.from).max(0.06)).clamp(0., 1.));
    // (It comes to rest softly; what dyes its letters ends with it, for they have a colour of their own afterwards.)
    let moves = own.filter(|j| hot || cx.score.words[*j].act.is_none()).and_then(|j| cx.fixed(j));
    let carried = Carried::by(cx.doing(moves, &text, WHITE, &|p| Some(at + p * size)), &text);
    let w = Word { name, face, half: 0.5 * text.width, text, at, size, wide: 1., up, down, own, moves, j: own.unwrap_or(0), hot, past: !hot && since > 0., towards, since, carried };
    match set {
        Padded => puffed(cx, w),
        Headlight => headlit(cx, &w),
        Leather => studded(cx, &w),
        Hound => howled(cx, &w),
        Stitches => stitched(cx, &w),
        Katana => slashed(cx, &w),
        Tarot => dealt(cx, w),
        Megalith => carved(cx, &w),
        Quest => gilded(cx, &w),
        Tavern => poured(cx, &w),
        Chainsaw => patched(cx, &w),
        Gambit => played(cx, &w),
        Ballroom => balled(cx, &w),
        _ => sawn(cx, &w),
    }
}

impl Word<'_> {
    /// Its own points (ems) on the screen, where its letters have carried them.
    fn on(&self, cx: &Cx, p: Vec2) -> Pos2 {
        let p = self.carried.at(p, To::Letters).0;
        cx.mid + (self.at + v(p.x * self.wide, p.y) * self.size) * cx.u
    }

    fn px(&self, cx: &Cx) -> f32 {
        self.size * cx.u
    }

    /// A drawing about its middle, a hundred units to the em, where the word rests: `carry` brings it to where it is.
    fn art<'a>(&self, cx: &'a mut Cx) -> Art<'a> {
        let (mid, u) = (cx.mid + self.at * cx.u, self.px(cx) / 100.);
        Art { out: &mut cx.out, mid, u, t: cx.t, cues: Cues::default() }
    }

    /// What was drawn on it since `mark` moves with what it is fixed `to`.
    fn carry(&self, cx: &mut Cx, mark: (usize, usize), to: To) {
        if self.carried.rests() {
            return;
        }
        let (origin, px, wide) = (cx.mid + self.at * cx.u, self.px(cx), self.wide);
        cx.out.carry(mark, &|p| {
            let q = (p - origin) / px;
            let (q, strong) = self.carried.at(v(q.x / wide, q.y), to);
            (origin + v(q.x * wide, q.y) * px, strong)
        });
    }

    /// The letters, each point in the colour `tint` gives it (ems), over what `behind` draws with
    /// the way each letter stands.
    fn letters(&self, cx: &mut Cx, tint: impl Fn(Vec2) -> Color32 + 'static, behind: impl FnOnce(&mut Canvas, Each, On)) {
        let (at, size, wide) = (self.at, self.size, self.wide);
        let (origin, px) = (cx.mid + at * cx.u, self.px(cx));
        let stand = Stand { size, way: Box::new(move |p| Some(at + v(p.x * wide, p.y) * size)), colour: WHITE, alpha: 1. };
        cx.stamp_with(&Set { own: self.moves, ..Set::plain(self.name, self.face) }, stand, 1., Blur::None, |out, each, on| {
            behind(out, each, on);
            out.tint = Some(Box::new(move |p| tint((p - origin) / px)));
        });
        cx.out.tint = None;
    }

    /// The same with a line about each letter and copies of the word behind it.
    fn set(&self, cx: &mut Cx, tint: impl Fn(Vec2) -> Color32 + 'static, (edge, width): (Color32, f32), behind: &[(Vec2, Color32)]) {
        let (px, fade) = (self.px(cx), cx.fade);
        self.letters(cx, tint, |out, each, on| {
            for (off, c) in behind {
                out.word(&self.text, px, a(*c, fade * c.a() as f32 / 255.), Blur::Few, each, &|q| on(q + *off));
            }
            out.traced(&self.text, px, a(edge, fade), (width * px).max(1.), 1., each, on);
        });
    }

    /// Soft light behind it.
    fn glow(&self, cx: &mut Cx, colour: Color32, strong: f32) {
        let (mid, px) = (self.on(cx, Vec2::ZERO), self.px(cx));
        let r = v(self.half + 0.5, 0.78) * px;
        cx.out.haze(a(colour, strong * cx.fade), &|x| ellipse(mid, r * (0.22 + x), 22));
    }

    /// A line along the edge of every letter, moved by `off` (ems).
    fn edge(&self, cx: &mut Cx, off: Vec2, width: f32, c: Color32) {
        let (origin, px, wide) = (cx.mid + self.at * cx.u, self.px(cx), self.wide);
        let on = |p: Vec2| { let p = self.carried.whole(p + off); Some(origin + v(p.x * wide, p.y) * px) };
        cx.out.traced(&self.text, px, c, width * px, 1., &|l, _| Some(self.carried.pose(l.i)), &on);
    }

    /// How brightly it stands: sung, already sung, still to come.
    fn state<T>(&self, sung: T, past: T, next: T) -> T {
        if self.hot { sung } else if self.past { past } else { next }
    }
}

/// Three tones from the top of the capitals to their foot.
fn tones(w: &Word, [top, mid, low]: [Color32; 3]) -> impl Fn(Vec2) -> Color32 + 'static {
    let (up, down) = (w.up, w.down);
    move |p| {
        let y = ((p.y + up) / (up + down)).clamp(0., 1.);
        if y < 0.5 { blend(top, mid, 2. * y) } else { blend(mid, low, 2. * y - 1.) }
    }
}

/// "Rook B1": the cream of a white piece. The sung word stands on the colour of the last move, and a
/// square that is named is one of the board.
fn played(cx: &mut Cx, w: &Word) {
    let light = w.own.and_then(|_| chess::light(w.name));
    let hot = w.hot && w.own.is_some();
    let (cream, brown, fade) = (ink(0xEFD8B2), ink(0xA87448), cx.fade);
    let tile = if hot { Some(ink(0xFFD84A)) } else { light.map(|light| if light { cream } else { brown }) };
    if let Some(c) = tile {
        let come = if hot { spring(w.since + 0.05, 0.28, 0.6).max(0.3) } else { 1. };
        let r = v(w.half + 0.15, (0.5 * (w.up + w.down) + 0.14) * come);
        for (off, c) in [(0.07, a(BLACK, 0.5 * fade)), (0., a(c, fade))] {
            let mid = v(off, off + 0.5 * (w.down - w.up));
            let corners = [v(-r.x, -r.y), v(r.x, -r.y), r, v(-r.x, r.y)].map(|p| w.on(cx, mid + p));
            cx.out.fill(&corners, c);
        }
    }
    let tone = match (hot, light) {
        (true, _) => [0x4A3012, 0x2A190A, 0x170D05],
        (_, Some(true)) => [0x9A6638, 0x7C4E28, 0x5E391B],
        (_, Some(false)) => [0xFFFDF6, 0xF6EAD2, 0xDFC9A2],
        _ => w.state([0xFFFDF6, 0xF3E3C6, 0xD2B88E], [0xFFFDF6, 0xF3E3C6, 0xD2B88E], [0xC9A67C, 0xA88058, 0x7F5C3C]),
    }.map(ink);
    let dark = ink(0x150C06);
    let edge = if tile.is_some() { (a(dark, 0.), 0.) } else { (dark, 0.07) };
    let under: &[(Vec2, Color32)] = if tile.is_some() { &[] } else { &[(v(0.045, 0.075), a(dark, 0.75))] };
    w.set(cx, tones(w, tone), edge, under);
}

/// "Madhouse": letters stuffed like the wall, a button in the middle of every stem. The sung one
/// swells out of the padding.
fn puffed(cx: &mut Cx, mut w: Word) {
    let swell = if w.hot && w.own.is_some() { (-3.5 * w.since.max(0.)).exp() * (13. * w.since.max(0.)).cos() } else { 0. };
    w.size *= 1. + if w.hot { 0.05 } else { 0. } - 0.11 * swell;
    let tone = w.state([0xFFB09A, 0xE8382A, 0x8A100C], [0xFFFDEC, 0xEBDDAE, 0xA08E5C], [0x9A9070, 0x7A7050, 0x4A4228]).map(ink);
    if w.hot {
        w.glow(cx, ink(0xFFE9A8), 0.3);
    }
    let dark = ink(0x17110A);
    w.set(cx, tones(&w, tone), (dark, 0.085), &[(v(0.05, 0.085), a(dark, 0.5)), (v(0.03, 0.05), a(dark, 0.8))]);
    // (Light on every upper edge makes them round.)
    let (px, fade) = (w.px(cx), cx.fade);
    let shine = blend(tone[0], WHITE, 0.55);
    w.edge(cx, v(0.008, 0.014), 0.02, a(shine, 0.8 * fade));
    for x in w.text.ink(0.02, 0.).into_iter().filter(|x| x[1] - x[0] > 0.07) {
        let p = w.on(cx, v(0.5 * (x[0] + x[1]), 0.02));
        cx.out.fill(&circle(p, 0.034 * px), a(dark, 0.75 * fade));
        cx.out.fill(&circle(p - v(0.006, 0.008) * px, 0.02 * px), a(shine, fade));
    }
}

/// "Nightrider": letters that throw the light back as road signs do. The headlight runs along
/// them, the tail light draws its line below.
fn headlit(cx: &mut Cx, w: &Word) {
    let fade = cx.fade;
    let (red, beam) = (ink(0xFF2440), ink(0xFFF6D8));
    let (night, sign) = (ink(0x2C3C6E), ink(0xBFE2FF));
    let (half, sung) = (w.half, w.hot && w.own.is_some());
    let lamp = mix(-half - 0.3, half + 0.3, w.towards);
    let base = w.state(0.5, 0.78, 0.16);
    if w.hot {
        w.glow(cx, ink(0x7FB4FF), 0.22);
    }
    w.set(cx, move |p| {
        let lit = if sung { (if p.x < lamp { 0.8 } else { 0.14 }) + 0.7 * (-((p.x - lamp) / 0.42).powi(2)).exp() } else { base };
        let c = blend(night, sign, lit.min(1.));
        blend(c, beam, if sung { (-((p.x - lamp) / 0.5).powi(2)).exp() } else { 0. })
    }, (ink(0x03050E), 0.075), &[(v(-0.05, 0.05), a(ink(0xFF2D6E), 0.55))]);
    if w.own.is_none() || !w.hot && !w.past {
        return;
    }
    let gone = if w.hot { 1. } else { (1. - 0.5 * (w.since - 0.5)).clamp(0.22, 1.) };
    let mark = cx.out.mark();
    let mut art = w.art(cx);
    let (foot, from, to) = (100. * (w.down + 0.16), -100. * half, 100. * if w.hot { lamp.clamp(-half, half) } else { half });
    for (y, wide) in [(0., 5.), (8., 2.6)] {
        let line = [v(from - 14., foot + y), v(to, foot + y)];
        art.line(line, 3.4 * wide, a(red, 0.24 * gone * fade));
        art.line(line, wide, a(red, gone * fade));
        art.line(line, 0.3 * wide, a(ink(0xFFD0C8), gone * fade));
    }
    if w.hot {
        art.halo(v(100. * lamp, -4.), v(70., 70.), a(beam, 0.5 * fade));
        art.halo(v(to, foot + 3.), v(42., 20.), a(red, 0.9 * fade));
    }
    w.carry(cx, mark, To::Word);
}

/// "Hell Bent for Leather": black leather with a steel edge. The sung word burns, and studs are
/// punched into the strap under it.
fn studded(cx: &mut Cx, w: &Word) {
    let fade = cx.fade;
    let (px, light) = (w.px(cx), ink(0xF4F2F8));
    let tone = w.state([0xFFF6C8, 0xFF9A2A, 0xC81A10], [0x6A5A66, 0x2E242C, 0x100B0E], [0x2E272C, 0x181216, 0x0A0709]).map(ink);
    let steel = w.state(ink(0xFFF1D0), ink(0xE2E6F0), ink(0x8A8C9A));
    if w.hot {
        w.glow(cx, ink(0xFF5A14), 0.42);
    }
    let text = w.text.clone();
    w.letters(cx, tones(w, tone), |out, each, on| {
        out.word(&text, px, a(BLACK, 0.8 * fade), Blur::Few, each, &|q| on(q + v(-0.04, 0.07)));
        out.traced(&text, px, a(BLACK, fade), 0.15 * px, 1., each, on);
        out.traced(&text, px, a(steel, fade), 0.085 * px, 1., each, on);
        out.traced(&text, px, a(ink(0x2A2028), fade), 0.03 * px, 1., each, on);
    });
    if w.own.is_none() || !w.hot && !w.past {
        return;
    }
    let n = ((2. * w.half / 0.17).round() as usize).max(2);
    let (half, y) = (100. * w.half, 100. * (w.down + 0.2));
    let mark = cx.out.mark();
    let mut art = w.art(cx);
    art.box_at(v(0., y), v(2. * half + 8., 15.), 4., a(ink(0x1A1216), fade));
    art.line([v(-half, y - 6.), v(half, y - 6.)], 1.2, a(ink(0x6A5660), fade));
    for i in 0..n {
        let punched = (w.towards * n as f32 - i as f32).clamp(0., 1.);
        if punched <= 0. {
            break;
        }
        let c = v(-half + 2. * half * (i as f32 + 0.5) / n as f32, y);
        let r = 7.4 * (1. + 0.7 * (1. - punched));
        for (k, tone) in [1., 0.46, 0.2, 0.66].into_iter().enumerate() {
            let q = |k: usize| c + Vec2::angled(0.25 * TAU * k as f32 - 0.75 * PI) * r;
            art.shape([q(k), q(k + 1), c], a(blend(ink(0x241E26), light, tone), fade));
        }
        if punched < 1. {
            art.halo(c, v(26., 20.), a(ink(0xFFC46A), 0.8 * (1. - punched) * fade));
        }
    }
    w.carry(cx, mark, To::Word);
}

/// "Black Dog": moonlit silver that sinks into the mist. Claws go through the sung word, and
/// prints lead on under it.
fn howled(cx: &mut Cx, w: &Word) {
    let fade = cx.fade;
    let amber = ink(0xFFA21E);
    let tone = w.state([0xFFF4C8, 0xFFC04A, 0xE8780E], [0xFAFDFF, 0xB9C9D6, 0x4A5E72], [0x7E90A0, 0x55677A, 0x26333F]).map(ink);
    if w.hot {
        w.glow(cx, amber, 0.3);
    }
    let dark = ink(0x03060A);
    w.set(cx, tones(w, tone), (dark, 0.07), &[(v(0.02, 0.06), a(dark, 0.7))]);
    if w.own.is_none() || !w.hot && !w.past {
        return;
    }
    let mark = cx.out.mark();
    let mut art = w.art(cx);
    // Three claws, quick as a paw.
    let (tear, gone) = (smooth(w.since / 0.13), 1. - smooth((w.since - 0.25) / 0.4));
    if gone > 0. {
        let mid = 100. * w.half * (rnd(w.j, 5) - 0.5);
        for i in 0..3 {
            let from = v(mid + 26. * (i as f32 - 1.) + 24., -100. * w.up - 14.);
            let to = v(mid + 26. * (i as f32 - 1.) - 24., 100. * w.down + 14.);
            let (tip, side) = (from + (to - from) * tear, v(4.4, 1.6));
            let belly = (from + tip) * 0.5 + v(3.5, 0.);
            art.shape([from, belly + side, tip, belly - side], a(amber, gone * fade));
            art.shape([from, belly + side * 0.55, tip, belly - side * 0.55], a(dark, gone * fade));
        }
    }
    let n = ((2. * w.half / 0.42) as usize).max(1);
    for i in 0..n {
        let shown = smooth(4. * (w.towards * n as f32 - i as f32)) * if w.hot { 1. } else { (1. - 0.55 * (w.since - 1.)).clamp(0., 1.) };
        if shown <= 0. {
            continue;
        }
        let at = v(100. * w.half * (2. * (i as f32 + 0.5) / n as f32 - 1.), 100. * (w.down + 0.2) + if i % 2 == 0 { -4. } else { 4. });
        let c = a(w.state(amber, ink(0x9DB4C8), dark), 0.95 * shown * fade);
        art.oval(at, v(5.6, 4.6), c);
        for k in 0..4 {
            let d = Vec2::angled(-0.95 + 0.63 * k as f32);
            art.oval(at + d * v(8.4, 7.4), v(2.7, 2.2), c);
            art.line([at + d * v(11.6, 10.4), at + d * v(14., 12.6)], 1.1, c);
        }
    }
    w.carry(cx, mark, To::Word);
}

/// "Dr. Stein": letters sewn together from two halves. Current runs over the one being sung.
fn stitched(cx: &mut Cx, w: &Word) {
    let (fade, t) = (cx.fade, cx.t);
    let (dark, thread) = (ink(0x07100A), ink(0x1A2418));
    let tone = w.state([0xF6FFD0, 0x9CFF5A, 0x2A9A3A], [0xE4F4C4, 0x9CC07E, 0x4A7048], [0x6A8468, 0x48604C, 0x22342A]).map(ink);
    let live = if w.hot { 0.75 + 0.25 * (23. * t).sin() * (7.3 * t).cos() } else { 0. };
    if w.hot {
        w.glow(cx, ink(0x5CFF6A), 0.42 * live);
    }
    w.set(cx, tones(w, tone), (dark, 0.075), &[(v(0.03, 0.07), a(dark, 0.8))]);
    let cuts = w.text.ink(0.03, 0.05);
    let (half, up) = (100. * w.half, 100. * w.up);
    let sung = w.hot && w.own.is_some();
    let reach = mix(-half - 13., half + 13., w.towards);
    let seed = w.j;
    let mark = cx.out.mark();
    let mut art = w.art(cx);
    for [from, to] in cuts {
        let y = |x: f32| 100. * (0.03 + 0.05 * x);
        art.line([v(100. * from, y(from)), v(100. * to, y(to))], 2., a(thread, fade));
        let n = ((to - from) / 0.075).round().max(1.) as usize;
        for i in 0..n {
            let x = from + (to - from) * (i as f32 + 0.5) / n as f32;
            art.line([v(100. * x - 0.8, y(x) - 5.6), v(100. * x + 0.8, y(x) + 5.6)], 2., a(thread, fade));
        }
    }
    for side in [-1., 1.].into_iter().filter(|_| w.hot) {
        let p = v(side * (half + 11.), 0.);
        art.line([p - v(side * 9., 0.), p], 7., a(ink(0x6A7A7A), fade));
        art.rect(p, v(5.4, 16.), a(ink(0xD8E4E4), fade));
        art.halo(p, v(26., 26.), a(ink(0xB48AFF), 0.8 * live * fade));
    }
    if sung {
        let to = v(reach.max(-half), -up - 9.);
        art.arc(v(-half - 11., -8.), to, 2 + seed % 5, ink(0xB48AFF), 1.7, 0.9 * live * fade);
        art.halo(to, v(30., 30.), a(ink(0xE8D8FF), 0.9 * fade));
    }
    w.carry(cx, mark, To::Letters);
}

/// "Samouraï de l'univers": each word is cut through as it is sung, and closes again.
fn slashed(cx: &mut Cx, w: &Word) {
    let (fade, px) = (cx.fade, w.px(cx));
    let (red, dark) = (ink(0xF0322E), ink(0x0A0414));
    let tone = w.state([0xFFFFFF, 0xFFF1E0, 0xFFC2A4], [0xFFF6F0, 0xFFC4B4, 0xE8686A], [0xB4A6DC, 0x8272B0, 0x4E3E7E]).map(ink);
    let sung = w.hot && w.own.is_some();
    if w.hot {
        w.glow(cx, red, 0.4);
    }
    let open = if sung { (1. - smooth((w.since - 0.08) / 0.5)) * smooth(w.since / 0.07) } else { 0. };
    let way = Vec2::angled(-0.42 + 0.3 * (rnd(w.j, 3) - 0.5)) * if w.j % 2 == 0 { v(1., 1.) } else { v(1., -1.) };
    let mid = w.on(cx, v(0., 0.5 * (w.down - w.up)));
    let mark = cx.out.mark();
    w.set(cx, tones(w, tone), (dark, 0.075), &[(v(-0.045, 0.055), a(red, w.state(0.95, 0.7, 0.25)))]);
    if open > 0. {
        let apart = way * 0.1 * px * open;
        cx.out.cut(mark, &[(mid, way)], &|side, p| if side & 1 == 1 { p + apart } else { p - apart });
    }
    let flash = if sung { w.since / 0.34 } else { 1. };
    if (0. ..1.).contains(&flash) {
        let long = (w.half + 0.55) * px;
        let on = |f: f32| mid + way * long * (2. * f.clamp(0., 1.) - 1.);
        let line = [on(2.4 * flash - 1.4), on(3.4 * flash)];
        cx.out.stroke(&line, false, 0.12 * px, a(red, 0.5 * (1. - flash) * fade));
        cx.out.stroke(&line, false, 0.032 * px, a(WHITE, (1. - flash * flash) * fade));
        cx.out.fill(&super::super::super::draw::sparkle(line[1], 0.2 * px * (1. - flash)), a(WHITE, fade));
    }
}

/// "Tarot Woman": every word lies on a card of its own. It is turned over when its turn comes.
fn dealt(cx: &mut Cx, mut w: Word) {
    let fade = cx.fade;
    let gold = ink(0xF0BC4A);
    let turned = if w.own.is_none() { 1. } else { smooth((w.since + 0.13) / 0.3) };
    let side = (PI * turned).cos();
    let open = side < 0.;
    let lift = if w.hot && w.own.is_some() { 0.07 * smooth(w.since / 0.2) } else { 0. };
    w.at.y -= lift * w.size;
    w.wide = side.abs().max(0.03);
    let (x, top, foot) = (100. * w.wide * (w.half + 0.115), -100. * (w.up + 0.21), 100. * (w.down + 0.21));
    let (mid, high) = (v(0., 0.5 * (top + foot)), foot - top);
    if w.hot {
        w.glow(cx, ink(0xFFD27A), 0.55);
    }
    let numeral = ["O", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV", "XV", "XVI", "XVII", "XVIII", "XIX", "XX", "XXI"][w.j % 22];
    let paper = if open { w.state(ink(0xFFF3D2), ink(0xD9C49A), ink(0xD9C49A)) } else { ink(0x1C0C3C) };
    let trim = if open { ink(0xB4741E) } else { a(gold, 0.75) };
    let wide = w.wide;
    let mark = cx.out.mark();
    let mut art = w.art(cx);
    art.box_at(mid + v(3., 6.), v(2. * x, high), 7., a(BLACK, 0.55 * fade));
    art.box_at(mid, v(2. * x, high), 7., a(gold, fade));
    art.box_at(mid, v(2. * x - 3.4 * wide, high - 3.4), 6., a(paper, fade));
    let c = |k: f32, y: f32| v(k * (x - 6. * wide), y);
    for (from, to) in [(c(-1., top + 6.), c(1., top + 6.)), (c(1., top + 6.), c(1., foot - 6.)), (c(1., foot - 6.), c(-1., foot - 6.)), (c(-1., foot - 6.), c(-1., top + 6.))] {
        art.line([from, to], 1.1, a(trim, fade));
    }
    if wide > 0.6 {
        for y in [top + 13., foot - 13.] {
            for k in [-1., 1.] {
                art.omen(c(k, y) - v(9. * k, 0.), 4., 2, a(trim, fade));
            }
        }
        art.label(Face::Serif, numeral, v(0., foot - 12.5), 11., a(trim, fade));
        art.omen(v(0., top + 12.5), 5.4, w.j, a(trim, fade));
    }
    w.carry(cx, mark, To::Word);
    let tone = if open { w.state([0xC8203A, 0x9A1236, 0x4E0A2E], [0x4E2A5E, 0x3A1848, 0x240C30], [0; 3]).map(ink) } else { [0xE8C878, 0xB48A3E, 0x7A5420].map(ink) };
    w.set(cx, tones(&w, tone), (paper, 0.03), &[]);
}

/// "Stonehenge": hewn from the stone. The sung word glows from within, and the runes under it
/// catch fire one after the other.
fn carved(cx: &mut Cx, w: &Word) {
    const RUNES: [&[[f32; 4]]; 8] = [
        &[[0., -1., 0., 1.], [0., -1., 0.7, -0.5], [0., -0.3, 0.7, 0.2]],
        &[[-0.4, -1., -0.4, 1.], [-0.4, -1., 0.5, -0.4], [0.5, -0.4, 0.5, 1.]],
        &[[0., -1., 0., 1.], [0., -0.4, 0.6, 0.], [0.6, 0., 0., 0.4]],
        &[[0., -1., 0., 1.], [-0.6, -0.5, 0., -1.], [0., -1., 0.6, -0.5]],
        &[[-0.5, -1., -0.5, 1.], [-0.5, -1., 0.5, -0.5], [0.5, -0.5, -0.5, 0.], [-0.5, 0., 0.5, 1.]],
        &[[0.4, -1., -0.4, 0.], [-0.4, 0., 0.4, 1.]],
        &[[-0.5, -1., -0.5, 1.], [0.5, -1., 0.5, 1.], [-0.5, -0.4, 0.5, 0.4]],
        &[[-0.5, 1., 0., -1.], [0., -1., 0.5, 1.], [-0.6, 0.2, 0.6, 0.2]],
    ];
    let fade = cx.fade;
    let (fire, deep) = (ink(0xFF8A2C), ink(0x10161A));
    let (low, high) = w.state((ink(0xC88A54), ink(0xFFF6DC)), (ink(0x7E8078), ink(0xF0ECDE)), (ink(0x363E42), ink(0x737C7C)));
    let seed = 91. * w.j as f32;
    let (down, up) = (w.down, w.up);
    let heat = if w.hot { 0.75 } else if w.past { 0.75 * (-1.6 * (w.since - 0.4).max(0.)).exp() } else { 0. };
    if w.hot {
        w.glow(cx, fire, 0.36);
    }
    w.set(cx, move |p| {
        let c = blend(low, high, tales::grain(p * 90. + v(seed, 0.)));
        blend(c, fire, heat * ((p.y + up) / (up + down)).clamp(0., 1.).powi(2))
    }, (deep, 0.075), &[(v(0.05, 0.08), a(deep, 0.95)), (v(0.025, 0.04), a(blend(low, deep, 0.45), 1.)), (v(-0.014, -0.02), blend(high, WHITE, 0.3))]);
    if w.own.is_none() || !w.hot && !w.past {
        return;
    }
    let n = ((2. * w.half / 0.19) as usize).max(1);
    let mark = cx.out.mark();
    let mut art = w.art(cx);
    for i in 0..n {
        let lit = smooth(2. * (w.towards * n as f32 - i as f32)) * if w.hot { 1. } else { (1. - 0.6 * (w.since - 0.8)).clamp(0.16, 1.) };
        let at = v(100. * w.half * (2. * (i as f32 + 0.5) / n as f32 - 1.), 100. * (down + 0.21));
        art.halo(at, v(17., 17.), a(fire, 0.55 * lit * fade));
        for [ax, ay, bx, by] in RUNES[(w.j * 3 + i * 5) % 8] {
            let line = [at + v(*ax, *ay) * 6.4, at + v(*bx, *by) * 6.4];
            art.line(line, 2.3, a(blend(deep, ink(0xFFD48A), lit), (0.35 + 0.65 * lit) * fade));
        }
    }
    if w.hot && w.since < 0.8 {
        for i in 0..16 {
            // Chips fall where the chisel was.
            let f = w.since / 0.8;
            let p = v(100. * w.half * (2. * rnd(i, 7) - 1.) + 22. * f * (rnd(i, 9) - 0.5), 100. * down - 20. + 95. * f * f * (0.5 + rnd(i, 8)));
            art.dot(p, 1.2 + 2.2 * rnd(i, 10), a(blend(low, high, rnd(i, 11)), (1. - f) * fade));
        }
    }
    w.carry(cx, mark, To::Word);
}

/// "Big Balls": polished gold with a dark rim. The sung word is white-hot, and the first round letter
/// of a word is a ball. (The one that hops along is `ball::hop`.)
fn balled(cx: &mut Cx, w: &Word) {
    let (fade, rim, gold) = (cx.fade, ink(0x1E0710), ink(0xFFC63C));
    let tone = w.state([0xFFFFFF, 0xFFEFB4, 0xF7A81E], [0xFFF3C4, 0xEFBB50, 0x9A5514], [0xE4D2B4, 0xB08F6A, 0x6B4A3A]).map(ink);
    if w.hot {
        w.glow(cx, gold, 0.5);
    }
    w.set(cx, tones(w, tone), (rim, 0.085), &[(v(0.028, 0.065), a(rim, 0.85))]);
    w.edge(cx, Vec2::ZERO, 0.016, a(w.state(ink(0xC8740A), ink(0xFFF0B8), ink(0x4A3028)), 0.7 * fade));
    let Some(j) = w.own.filter(|j| cx.score.words[*j].act.is_none()) else { return };
    let round = |c: char| matches!(c, 'O' | 'Ö' | '0');
    let Some((i, (shape, at))) = w.name.chars().position(round).and_then(|i| Some((i, w.text.letters.get(i)?.clone()))) else { return };
    let (at, r) = (100. * (at + shape.mid), 100. * (0.5 * w.up + 0.035));
    let mark = cx.out.mark();
    let mut art = w.art(cx);
    art.dot(at + v(2.8, 6.5), r + 5., a(rim, 0.85));
    art.dot(at, r + 7., rim);
    art.dot(at, r + 2.5, blend(gold, rim, w.state(0., 0.15, 0.55)));
    let spin = 0.5 * art.t + j as f32;
    art.ball(at, r - 1.5, guests::ALL[(5 * j + 2) % guests::ALL.len()], [spin, 0.35], 0., 1.);
    if !w.hot && !w.past {
        art.dot(at, r, a(rim, 0.42));
    }
    cx.out.dim(mark, &|_| fade);
    w.carry(cx, mark, To::Letter(i));
}

/// "Emerald Sword": gold, as the first letter of an old book. The sung word is emerald, and the
/// sword is drawn under it.
fn gilded(cx: &mut Cx, w: &Word) {
    let fade = cx.fade;
    let (green, gold, dark) = (ink(0x2FE48A), ink(0xFFD46A), ink(0x05180F));
    let tone = w.state([0xF4FFF4, 0x4CF0A0, 0x067A4A], [0xFFFBE2, 0xF6C95E, 0x9C5A18], [0xC2C8A8, 0x8E9A7E, 0x55624E]).map(ink);
    if w.hot {
        w.glow(cx, green, 0.42);
    }
    w.set(cx, tones(w, tone), (dark, 0.075), &[(v(0.03, 0.06), a(dark, 0.85))]);
    w.edge(cx, Vec2::ZERO, 0.014, a(w.state(gold, ink(0xFFF3C0), ink(0x3A4A38)), 0.75 * fade));
    let gone = if w.hot { 1. } else { 1. - smooth((w.since - 0.3) / 0.5) };
    if w.own.is_none() || gone <= 0. || w.since < 0. {
        return;
    }
    let (half, y, c) = (100. * w.half, 100. * (w.down + 0.17), move |c: Color32| a(c, gone * fade));
    let mark = cx.out.mark();
    let mut art = w.art(cx);
    let (guard, tip) = (-half + 17., mix(-half + 24., half + 8., smooth(w.towards)));
    art.halo(v(tip, y), v(40., 22.), c(a(green, 0.8)));
    art.shape([v(guard, y - 3.7), v(tip - 9., y - 3.), v(tip, y), v(guard, y)], c(blend(green, WHITE, 0.62)));
    art.shape([v(guard, y), v(tip, y), v(tip - 9., y + 3.), v(guard, y + 3.7)], c(blend(green, dark, 0.25)));
    art.line([v(-half, y), v(guard, y)], 4.6, c(ink(0x4A2E1A)));
    art.shape([v(guard - 2., y - 11.), v(guard + 3., y - 8.), v(guard + 2., y), v(guard + 3., y + 8.), v(guard - 2., y + 11.), v(guard - 3., y)], c(gold));
    art.dot(v(-half - 2., y), 4.2, c(gold));
    art.dot(v(-half - 2., y), 2.3, c(green));
    if w.hot {
        art.gleam(v(tip - 4., y), 6. + 2. * (9. * w.since).sin(), c(WHITE));
    }
    w.carry(cx, mark, To::Word);
}

/// "Drink": letters of glass. Beer rises in the sung one, and foam stands on it.
fn poured(cx: &mut Cx, w: &Word) {
    let (fade, t, px) = (cx.fade, cx.t, w.px(cx));
    let (glass, dark, foam) = (ink(0xFFE2B0), ink(0x160A04), ink(0xFFF8E6));
    let full = w.state(w.towards, 1., 0.);
    if w.hot {
        w.glow(cx, ink(0xFF9A1E), 0.36);
    }
    let empty = w.state([0x5A3A20, 0x3C2413, 0x28160B], [0x5A3A20, 0x3C2413, 0x28160B], [0xA08460, 0x7A5E40, 0x5A4028]).map(ink);
    w.set(cx, tones(w, empty), (dark, 0.085), &[(v(0.03, 0.07), a(dark, 0.8))]);
    if full > 0. {
        // (The surface rocks with the ship.)
        let (mid, at, size, u) = (cx.mid, w.at, w.size, cx.u);
        let surface = mix(w.down + 0.05, 0.13 - w.up, full);
        let rock = 0.05 * (1.9 * t + w.j as f32).sin() * (1. - 0.5 * full);
        let em = move |p: Pos2| ((p - mid) / u - at) / size;
        let level = move |p: Vec2| p.y - surface - rock * p.x - 0.012 * (17. * p.x + 6. * t).sin();
        let beer = [0xFFE27A, 0xF6A21E, 0xB4560A].map(ink);
        let mark = cx.out.mark();
        w.letters(cx, tones(w, beer), |_, _, _| {});
        cx.out.keep(mark, &|p| level(em(p)));
        let mark = cx.out.mark();
        let thick = 0.05 + 0.08 * full;
        w.letters(cx, move |p| blend(foam, ink(0xF2D8A0), (0.5 + 6. * level(p)).clamp(0., 1.)), |_, _, _| {});
        cx.out.keep(mark, &|p| level(em(p)) + thick);
        cx.out.keep(mark, &|p| 0.012 - level(em(p)));
        for i in 0..(5. * w.half) as usize + 4 {
            let f = (0.5 * t * (0.6 + rnd(i, 3)) + rnd(i, 4)).fract();
            let p = v(w.half * (2. * rnd(i, 5 + w.j as u32 % 9) - 1.) * 0.96, mix(w.down, surface, f));
            if w.text.ink(p.y, 0.).iter().any(|x| p.x > x[0] + 0.02 && p.x < x[1] - 0.02) {
                let c = w.on(cx, p);
                cx.out.fill(&circle(c, px * (0.008 + 0.012 * rnd(i, 6))), a(foam, 0.8 * fade));
            }
        }
        // Once full, it runs over.
        let over = smooth((full - 0.86) / 0.14);
        if over > 0. {
            for [from, to] in w.text.ink(0.07 - w.up, 0.) {
                let n = ((to - from) / 0.075).ceil().max(1.) as usize;
                for i in 0..=n {
                    let x = from + (to - from) * i as f32 / n as f32;
                    let r = (0.042 + 0.026 * rnd(i, (100. * from).abs() as u32) + 0.004 * (2.3 * t + 9. * x).sin()) * over;
                    let c = w.on(cx, v(x, -w.up - 0.004));
                    cx.out.fill(&circle(c, px * r), a(blend(foam, ink(0xF2DDB0), 0.4 * rnd(i, 9)), fade));
                }
            }
        }
    }
    w.edge(cx, Vec2::ZERO, 0.018, a(glass, w.state(0.9, 0.55, 0.45) * fade));
}

/// "Dead Skin Mask": hide, sawn through while it is sung and sewn up again behind the saw.
fn patched(cx: &mut Cx, w: &Word) {
    let (fade, t, px) = (cx.fade, cx.t, w.px(cx));
    let (dark, thread) = (ink(0x160804), ink(0x2A100A));
    let (low, high) = w.state((ink(0xD88A4A), ink(0xFFF0CC)), (ink(0xA8683E), ink(0xF6D4A4)), (ink(0x5A3422), ink(0x9A6A48)));
    let fall = 0.08 * if w.j % 2 == 0 { 1. } else { -1. };
    let (sung, seed) = (w.hot && w.own.is_some(), 47. * w.j as f32);
    let saw = mix(-w.half - 0.25, w.half + 0.25, w.towards);
    let healed = if w.own.is_none() { 1. } else if w.hot { 0. } else { smooth((w.since - 0.15) / 0.3) };
    if w.hot {
        w.glow(cx, ink(0xFF7A1E), 0.34);
    }
    let (up, down) = (w.up, w.down);
    let mark = cx.out.mark();
    w.set(cx, move |p| {
        let light = 1. - ((p.y + up) / (up + down)).clamp(0., 1.);
        blend(low, high, (0.72 * light + 0.5 * tales::grain(p * 120. + v(seed, 9.)) - 0.1).clamp(0., 1.))
    }, (dark, 0.085), &[(v(0.035, 0.07), a(dark, 0.85))]);
    let (mid, at, size, u) = (cx.mid, w.at, w.size, cx.u);
    let em = move |p: Pos2| ((p - mid) / u - at) / size;
    let heart = w.on(cx, v(0., 0.02));
    if sung || w.past && healed < 1. {
        let way = v(1., fall).normalized();
        let saw = w.carried.at(v(saw, 0.02), To::Word).0.x;
        cx.out.cut(mark, &[(heart, way)], &|side, p| {
            let open = 0.045 * px * (1. - healed) * if sung { smooth((saw - em(p).x) / 0.16) } else { 1. };
            p + way.rot90() * if side & 1 == 1 { open } else { -open }
        });
    }
    let cuts = if healed > 0. { w.text.ink(0.02, fall) } else { Vec::new() };
    let mark = cx.out.mark();
    let mut art = w.art(cx);
    for [from, to] in cuts {
        let y = |x: f32| 100. * (0.02 + fall * x);
        art.line([v(100. * from, y(from)), v(100. * to, y(to))], 1.8, a(thread, healed * fade));
        let n = ((to - from) / 0.07).round().max(1.) as usize;
        for i in 0..n {
            let x = from + (to - from) * (i as f32 + 0.5) / n as f32;
            let lean = if i % 2 == 0 { 2.2 } else { -2.2 };
            art.line([v(100. * x - lean, y(x) - 6.6), v(100. * x + lean, y(x) + 6.6)], 1.9, a(thread, healed * fade));
        }
    }
    w.carry(cx, mark, To::Letters);
    if !sung || w.towards >= 1. {
        return;
    }
    // The tip of the saw, from below; what it throws up is only dust.
    let mark = cx.out.mark();
    let mut art = w.art(cx);
    let tip = v(100. * saw, 100. * (0.02 + fall * saw) - 5.);
    let way = Vec2::angled(1.12 + 0.03 * (31. * t).sin());
    let side = way.rot90();
    let steel = [ink(0xF6EEE2), ink(0x8A7A70)];
    art.shape([tip + side * 5.6 + way * 3., tip - way * 1.5, tip - side * 5.6 + way * 3., tip - side * 6.6 + way * 62., tip + side * 6.6 + way * 62.], a(steel[0], fade));
    art.line([tip + way * 7., tip + way * 60.], 4., a(steel[1], fade));
    for i in 0..13 {
        let f = (i as f32 / 13. + 2.7 * t).fract();
        for (k, f) in [(1., f), (-1., 1. - f)] {
            let p = tip + way * (3. + 58. * f) + side * k * 6.2;
            art.shape([p - way * 1.8, p + side * k * 3., p + way * 1.8], a(dark, fade));
        }
    }
    for i in 0..18 {
        let f = (t * (1.6 + rnd(i, 3)) + rnd(i, 4)).fract();
        let d = Vec2::angled(-0.5 * PI - 1.1 * rnd(i, 5) + 0.25);
        let p = tip + d * (62. * f) + v(0., 46. * f * f);
        art.dot(p, 1. + 2.2 * rnd(i, 6), a(blend(high, ink(0xFFC06A), rnd(i, 7)), (1. - f) * fade));
    }
    w.carry(cx, mark, To::Word);
}

/// "Painkiller": letters of steel. A saw runs along the foot of the word being sung, the metal
/// white-hot where it cuts, and stays warm behind it.
fn sawn(cx: &mut Cx, w: &Word) {
    let (px, fade, t) = (w.px(cx), cx.fade, cx.t);
    let (dark, steel, light) = (ink(0x33406A), ink(0x9DB4DA), ink(0xF4F9FF));
    let (hot, white) = (ink(0xFF6A18), ink(0xFFF3CC));
    let (up, down, half, sung) = (w.up, w.down, w.half, w.hot && w.own.is_some());
    let cut = (w.towards - 0.5) * 2. * half;
    if w.hot {
        w.glow(cx, hot, 0.36);
    }
    let lit = if w.hot { 1. } else if w.past { 0.72 } else { 0.34 };
    let warm = if w.past { (-(w.since - 0.4).max(0.) / 0.8).exp() } else { 0. };
    w.letters(cx, move |p| {
        // (Sky above, a dark horizon, ground light below: chrome.)
        let y = ((p.y + up) / (up + down)).clamp(0., 1.);
        let c = if y < 0.5 { blend(light, steel, 2. * y) } else { blend(dark, light, (2. * y - 1.).powf(1.4)) };
        let c = blend(ink(0x141A2C), c, lit);
        let heat = if sung { if p.x < cut { 0.35 + 0.65 * (-(cut - p.x) / 0.9).exp() } else { (-(p.x - cut) / 0.12).exp() } } else { warm };
        blend(c, blend(hot, white, (heat - 0.35).max(0.) * 1.5), heat * mix(0.45, 1., y))
    }, |out, each, on| {
        for (off, c) in [(v(-0.055, 0.07), ink(0x05060C)), (v(-0.03, 0.038), ink(0x5A1026))] {
            out.word(&w.text, px, a(c, 0.95 * fade), Blur::Few, each, &|q| on(q + off));
        }
        out.traced(&w.text, px, a(ink(0x05060C), fade), 0.05 * px, 1., each, on);
    });
    if !sung || w.towards >= 1. && w.since > 1.2 {
        return;
    }
    // The saw itself, and what it throws.
    let gone = if w.towards < 1. { 1. } else { 1. - smooth((w.since - 0.6) / 0.6) };
    let origin = w.on(cx, v(cut, down + 0.1));
    let mut art = Art { out: &mut cx.out, mid: origin, u: px / 100., t, cues: Cues::default() };
    art.halo(Vec2::ZERO, v(74., 40.), a(white, 0.55 * gone * fade));
    let teeth: [Vec2; 48] = std::array::from_fn(|i| Vec2::angled(-7. * t + TAU * ((i / 3) as f32 + [0., 0.2, 0.64][i % 3]) / 16.) * [19., 25., 20.][i % 3] * gone);
    art.shape(teeth, a(ink(0xC6D8F2), fade));
    art.dot(Vec2::ZERO, 14. * gone, a(ink(0x4A5A80), fade));
    art.rim(Vec2::ZERO, Vec2::splat(12. * gone), 1.6, a(light, fade));
    art.dot(Vec2::ZERO, 4. * gone, a(ink(0x0A0D18), fade));
    if gone > 0.5 {
        art.sparks(v(-8., 16.), v(-150., -20.), 13, 7 + w.j as u32);
    }
}
