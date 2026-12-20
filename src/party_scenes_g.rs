//! Songs of Sir's Focus playlist drawn by the scene kit, group G (`party_scenes`).

use super::*;

/// Faint in the verses, there in the intro and the long parts, a little more in the chorus.
const SOFT: Level = Level { intro: 0.9, verse: 0.45, build: 0.6, chorus: 0.8, solo: 1.0, outro: 0.5, beat: 0.05 };
/// Hushed in the verses, rising in the build, bright in the chorus.
const LIFT: Level = Level { intro: 0.25, verse: 0.3, build: 0.7, chorus: 1.3, solo: 1.0, outro: 0.2, beat: 0.4 };
/// Busy while nothing is sung, held back behind the words.
const RAVE: Level = Level { intro: 1.0, verse: 0.25, build: 0.45, chorus: 0.7, solo: 1.0, outro: 0.3, beat: 0.3 };
/// The emblem's own: it holds the eye in the intro and the breaks and keeps its place under words.
const EMBLEM: Level = Level { intro: 1.0, verse: 0.7, build: 0.8, chorus: 1.0, solo: 1.0, outro: 0.7, beat: 0.2 };

pub(super) const SONGS: [Song; 6] = [
    // Loser (Tame Impala): the inside of a lava lamp at dusk. Warm blobs rise slowly through slow
    // ribbons of orange and violet, a swirl turns behind them, and a cyclone hangs in the corner,
    // turning faster as the song lights up.
    song(
        "loser",
        "tameimpala",
        look(0xFFB36B, 0xD9B8FF, 0xAA89D4, 0xFF7A3D, 0x1A0828, 0x5A2A7A, [0xFF7A3D, 0x8A3DFF, 0xFFB36B], 0x0A0510, Air::Haze, Type::Wide),
        &[style(Kind::Glide), style(Kind::Echo), style(Kind::Stardust)],
        &[style(Kind::Tide)],
        83.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x2B0A4A, 0xC8501E], level: SOFT },
            Layer { paint: Paint::Rays { at: (0.0, 0.0), n: 10, turn: 0.12 }, colours: [0x8A3DFF, 0xFF7A3D], level: LIFT },
            Layer { paint: Paint::Ribbons { n: 5, y: -0.25, waves: 1.2, speed: 0.05 }, colours: [0xFF7A3D, 0x8A3DFF], level: SOFT },
            Layer { paint: Paint::Ribbons { n: 4, y: 0.55, waves: 0.8, speed: -0.04 }, colours: [0x8A3DFF, 0xFF9A4D], level: LIFT },
            Layer { paint: Paint::Sun { at: (-0.62, 0.55), r: 0.24, bands: 0 }, colours: [0xFF8A3D, 0x8A3DFF], level: SOFT },
            Layer { paint: Paint::Fall { shape: Shape::Bubble, n: 22, size: 0.045, speed: -0.06, sway: 0.8 }, colours: [0xFFB36B, 0xB98CFF], level: SOFT },
            Layer { paint: Paint::Fog { n: 4, y: 0.1, size: 0.4, speed: 0.02 }, colours: [0x6A2A9A, 0xFF7A3D], level: SOFT },
            Layer { paint: Paint::Motif { art: CYCLONE, at: (0.62, -0.55), size: 0.3, n: 1, moves: Move::Spin }, colours: [0xFFB36B, 0xB98CFF], level: EMBLEM },
        ],
    ),
    // Dracula (Tame Impala, JENNIE): a gothic night. A blood-red moon over a castle's skyline, bats
    // flapping through red mist, crimson drops falling; the vampire floats high in the corner, and
    // in the chorus the bats burst from the moon.
    song(
        "dracula",
        "tameimpala",
        look(0xFF4A5A, 0xE8E4FF, 0xA99FBD, 0xCF859E, 0x5A0A18, 0x5A0A18, [0xD81E2E, 0x7A0A1E, 0xE8E4FF], 0x0A0306, Air::Haze, Type::Narrow),
        &[style(Kind::Slant), style(Kind::Typeset), style(Kind::Constellation)],
        &[style(Kind::Spiral)],
        115.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x14020A, 0x7A0A1E], level: SOFT },
            Layer { paint: Paint::Stars { n: 70, drift: 0.002, warp: 0.0 }, colours: [0xE8E4FF, 0xFF3A4A], level: SOFT },
            Layer { paint: Paint::Sun { at: (0.6, -0.56), r: 0.22, bands: 0 }, colours: [0xD81E2E, 0x7A0A1E], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.78, height: 0.4, seed: 3 }, colours: [0x6A0A1A, 0x070106], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.75, size: 0.3, speed: 0.03 }, colours: [0xB01028, 0x300308], level: SOFT },
            Layer { paint: Paint::Fall { shape: Shape::Bat, n: 8, size: 0.05, speed: 0.05, sway: 0.9 }, colours: [0x9A1A2A, 0x300308], level: SOFT },
            Layer { paint: Paint::Burst { shape: Shape::Bat, at: (0.6, -0.56), n: 12, size: 0.07, every: 2 }, colours: [0xFF4A5A, 0x7A0A1E], level: LIFT },
            Layer { paint: Paint::Rings { at: (0.6, -0.56), every: 2, reach: 1.0, width: 0.006 }, colours: [0xFF4A5A, 0x7A0A1E], level: LIFT },
            Layer { paint: Paint::Fall { shape: Shape::Drop, n: 18, size: 0.014, speed: 0.3, sway: 0.1 }, colours: [0xD81E2E, 0x7A0A1E], level: LIFT },
            Layer { paint: Paint::Motif { art: VAMPIRE, at: (-0.62, -0.5), size: 0.3, n: 1, moves: Move::Float }, colours: [0xE8E4FF, 0xD81E2E], level: EMBLEM },
        ],
    ),
    // Arabella (Arctic Monkeys): a seventies paperback cover. A ringed planet and a small moon in a
    // teal starfield, a desert highway running to a rust horizon, and in the chorus the stars rush
    // past as warp streaks.
    song(
        "arabella",
        "arcticmonkeys",
        look(0xF2E3C6, 0x9FD6CC, 0x7DA8A2, 0xAF9D7E, 0x3A1A09, 0x7A2E0E, [0x2FB5A8, 0xC2571E, 0xF2E3C6], 0x050A0A, Air::Haze, Type::Retro),
        &[style(Kind::Typeset), style(Kind::Glide), style(Kind::Slant)],
        &[style(Kind::Rush)],
        90.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x06222A, 0xC2571E], level: STEADY },
            Layer { paint: Paint::Stars { n: 120, drift: 0.006, warp: 0.0 }, colours: [0xF2E3C6, 0x6AD6C8], level: SOFT },
            Layer { paint: Paint::Stars { n: 50, drift: 0.0, warp: 1.0 }, colours: [0xF2E3C6, 0x2FB5A8], level: Level { intro: 0.0, verse: 0.0, build: 0.4, chorus: 1.0, solo: 0.6, outro: 0.0, beat: 0.2 } },
            Layer { paint: Paint::Sun { at: (-0.62, -0.5), r: 0.09, bands: 0 }, colours: [0xF2E3C6, 0x2FB5A8], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.64, height: 0.09, rough: 0.3, speed: 0.04, rows: 3 }, colours: [0xC2571E, 0x2A0F06], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.64, speed: 0.5, cells: 14 }, colours: [0x2FB5A8, 0xC2571E], level: Level { intro: 1.2, verse: 0.5, build: 0.8, chorus: 1.2, solo: 1.3, outro: 0.8, beat: 0.1 } },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Bottom, spread: 0.7, sweep: 0.1 }, colours: [0xF2E3C6, 0xC2571E], level: LIFT },
            Layer { paint: Paint::Motif { art: PLANET, at: (0.55, -0.45), size: 0.36, n: 1, moves: Move::Float }, colours: [0xE9C98A, 0x2FB5A8], level: EMBLEM },
        ],
    ),
    // denial (ptasinski, RJ Pasin): no words, a dark tunnel of light rings. Blue and red outlines
    // rush at the eye, bars climb from the floor, and on each drop rings burst out of a red
    // no-entry sign that pulses and the tunnel flares.
    song(
        "denial",
        "ptasinski",
        look(0x4A8AFF, 0xBFD4FF, 0x8597C5, 0xD187A6, 0x7A0A14, 0x7A0A14, [0x2A6BFF, 0xFF2A3A, 0x9FC0FF], 0x03050C, Air::Edge, Type::Narrow),
        &[style(Kind::Ticker), style(Kind::Equaliser)],
        &[style(Kind::Tunnel)],
        86.0,
        &[
            Layer { paint: Paint::Tunnel { at: (0.0, 0.0), n: 14, sides: 0, twist: 0.0, speed: 0.5 }, colours: [0x2A6BFF, 0x0A1A5A], level: STEADY },
            Layer { paint: Paint::Tunnel { at: (0.0, 0.0), n: 8, sides: 6, twist: 0.12, speed: 0.3 }, colours: [0xFF2A3A, 0x4A0A14], level: LIFT },
            Layer { paint: Paint::Bars { n: 32, edge: Edge::Bottom, height: 0.3, both: false }, colours: [0x2A6BFF, 0xFF2A3A], level: LIFT },
            Layer { paint: Paint::Scan { gap: 0.02, glitch: 0.5 }, colours: [0x2A6BFF, 0xFF2A3A], level: LIFT },
            Layer { paint: Paint::Rings { at: (0.0, 0.0), every: 2, reach: 1.3, width: 0.008 }, colours: [0xFF2A3A, 0x2A6BFF], level: LIFT },
            Layer { paint: Paint::Frame { rim: Rim::Ticks, inset: 0.03 }, colours: [0x9FC0FF, 0x2A6BFF], level: SOFT },
            Layer { paint: Paint::Motif { art: NO_ENTRY, at: (0.0, -0.6), size: 0.26, n: 1, moves: Move::Pulse }, colours: [0xFF2A3A, 0xFFFFFF], level: EMBLEM },
            Layer { paint: Paint::Flash, colours: [0x2A6BFF, 0xFF2A3A], level: LIFT },
        ],
    ),
    // 1 AM (Civ): a New York street at one in the morning. A sodium-orange sky behind two rows of
    // towers, rain slanting through the street lights, a crowd jumping at the bottom as in a hardcore
    // show; a clock stands at one, and in the chorus the crowd and the rain pick up.
    song(
        "1am",
        "civ",
        look(0xFFA630, 0xE6D8C0, 0xB0A185, 0xFFA630, 0x140A02, 0x6A3A06, [0xFFA630, 0xFF6A00, 0xAFC8FF], 0x0A0804, Air::Grain, Type::Marker),
        &[style(Kind::Poster), style(Kind::Slant), style(Kind::Stickers)],
        &[style(Kind::Hinge)],
        115.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x0A0A14, 0x7A3A08], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.74, height: 0.5, seed: 7 }, colours: [0xFFA630, 0x120C06], level: STEADY },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Top, spread: 0.5, sweep: 0.02 }, colours: [0xFFA630, 0xFF7A00], level: LIFT },
            Layer { paint: Paint::Fog { n: 5, y: 0.8, size: 0.3, speed: 0.03 }, colours: [0xFF8A1E, 0x3A1A04], level: SOFT },
            Layer { paint: Paint::Rain { n: 50, slant: 0.15, speed: 1.2 }, colours: [0xAFC8FF, 0x5A6A8A], level: Level { intro: 0.5, verse: 0.5, build: 0.7, chorus: 1.0, solo: 0.8, outro: 0.5, beat: 0.0 } },
            Layer { paint: Paint::Crowd { n: 14, height: 0.16 }, colours: [0x120A04, 0xFFA630], level: LIFT },
            Layer { paint: Paint::Frame { rim: Rim::Panel, inset: 0.02 }, colours: [0xFFA630, 0x0A0804], level: LIFT },
            Layer { paint: Paint::Motif { art: CLOCK, at: (-0.65, -0.5), size: 0.28, n: 1, moves: Move::Pulse }, colours: [0xFFA630, 0xFFF4E0], level: EMBLEM },
        ],
    ),
    // Discord (The Living Tombstone): Eurobeat chaos. Rays and lasers whirl behind a tunnel of
    // squares that rushes in, stars streak past, confetti stars burst on the beat, and a unicorn
    // spins in the corner, quickest in the chorus.
    song(
        "discord",
        "thelivingtombstone",
        look(0x9BFF2B, 0xFFE0FA, 0xC595C2, 0xFF2BD6, 0x12021A, 0x6A0A5A, [0xFF2BD6, 0x9BFF2B, 0x2BF0FF], 0x0A0210, Air::Clear, Type::Heavy),
        &[style(Kind::Orbit), style(Kind::Glide), style(Kind::Prism)],
        &[style(Kind::Kaleidoscope)],
        105.0,
        &[
            Layer { paint: Paint::Rays { at: (0.0, 0.0), n: 16, turn: 0.5 }, colours: [0x9BFF2B, 0xFF2BD6], level: RAVE },
            Layer { paint: Paint::Tunnel { at: (0.0, 0.0), n: 12, sides: 4, twist: 0.15, speed: 1.0 }, colours: [0xFF2BD6, 0x9BFF2B], level: SOFT },
            Layer { paint: Paint::Stars { n: 100, drift: 0.01, warp: 1.0 }, colours: [0xFFFFFF, 0x2BF0FF], level: STEADY },
            Layer { paint: Paint::Lasers { n: 8, at: (0.0, 0.0), spread: 3.0, sweep: 0.3 }, colours: [0x9BFF2B, 0xFF2BD6], level: RAVE },
            Layer { paint: Paint::Burst { shape: Shape::Star, at: (0.0, 0.5), n: 18, size: 0.04, every: 2 }, colours: [0x2BF0FF, 0xFFD02B], level: LIFT },
            Layer { paint: Paint::Rings { at: (0.0, 0.0), every: 1, reach: 1.2, width: 0.01 }, colours: [0xFF2BD6, 0x9BFF2B], level: LIFT },
            Layer { paint: Paint::Motif { art: UNICORN, at: (0.62, -0.5), size: 0.3, n: 1, moves: Move::Spin }, colours: [0xFFE0FA, 0xFF2BD6], level: EMBLEM },
            Layer { paint: Paint::Flash, colours: [0xFF2BD6, 0x9BFF2B], level: LIFT },
        ],
    ),
];

/// A cyclone with a ring of light about it.
const CYCLONE: &[Mark] = &[
    Mark::Glyph { text: "\u{1F300}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.03, ink: Ink::Second },
];

/// A vampire under a thin ring of moonlight.
const VAMPIRE: &[Mark] = &[
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.04, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F9DB}", at: (0.0, 0.0), size: 1.7, turn: 0.0, ink: Ink::Main },
];

/// A ringed planet with a ring of light about it.
const PLANET: &[Mark] = &[
    Mark::Glyph { text: "\u{1FA90}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 1.0, width: 0.02, ink: Ink::Second },
];

/// A no-entry sign: a red disc, a white bar, the glyph over them.
const NO_ENTRY: &[Mark] = &[
    Mark::Oval { at: (0.0, 0.0), r: (0.9, 0.9), turn: 0.0, ink: Ink::Dark },
    Mark::Ring { at: (0.0, 0.0), r: 0.9, width: 0.12, ink: Ink::Main },
    Mark::Line { pts: &[(-0.6, 0.6), (0.6, -0.6)], width: 0.14, ink: Ink::Main },
    Mark::Glyph { text: "\u{1F6AB}", at: (0.0, 0.0), size: 1.9, turn: 0.0, ink: Ink::Light },
];

/// A clock at one, in a ring of light.
const CLOCK: &[Mark] = &[
    Mark::Glyph { text: "\u{1F550}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 1.0, width: 0.03, ink: Ink::Second },
];

/// A unicorn, with a light at its horn.
const UNICORN: &[Mark] = &[
    Mark::Glyph { text: "\u{1F984}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 1.0, width: 0.03, ink: Ink::Second },
];
