//! Songs of Sir's Focus playlist drawn by the scene kit, group G (`party_scenes`).

use super::*;

/// Faint in the verses, there in the intro and the long parts, a little more in the chorus.
const SOFT: Level = Level { intro: 0.9, verse: 0.45, build: 0.6, chorus: 0.8, solo: 1.0, outro: 0.5 };
/// Hushed in the verses, rising in the build, bright in the chorus.
const LIFT: Level = Level { intro: 0.25, verse: 0.3, build: 0.7, chorus: 1.3, solo: 1.0, outro: 0.2 };
/// The emblem's own: it holds the eye in the intro and the breaks and keeps its place under words.
const EMBLEM: Level = Level { intro: 1.0, verse: 0.7, build: 0.8, chorus: 1.0, solo: 1.0, outro: 0.7 };

pub(super) const SONGS: [Song; 5] = [
    // Dracula (Tame Impala, JENNIE): the words in a column at the left, a gothic night at the right.
    // A blood-red moon behind a castle on its hill, red mist along its walls, thin crimson rain,
    // and the vampire floating in front of the moon; in the chorus the mist and the rain thicken.
    song(
        "dracula",
        "tameimpala",
        look(0xFF4A5A, 0xE8E4FF, 0xA99FBD, 0xCF859E, 0x5A0A18, 0x5A0A18, [0xD81E2E, 0x7A0A1E, 0xE8E4FF], 0x0A0306, Air::Haze, Type::Brush),
        &[style(Kind::Echo)],
        &[style(Kind::Prism)],
        Stage::Left,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x14020A, 0x7A0A1E], level: SOFT },
            Layer { paint: Paint::Stars { n: 60, drift: 0.002 }, colours: [0xE8E4FF, 0xFF3A4A], level: SOFT },
            Layer { paint: Paint::Sun { at: (0.6, 0.0), r: 0.26, bands: 0 }, colours: [0xD81E2E, 0x7A0A1E], level: STEADY },
            Layer { paint: Paint::Castle { horizon: 0.92, height: 0.5, seed: 3 }, colours: [0xA0142A, 0x070106], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.8, size: 0.3, speed: 0.03 }, colours: [0xB01028, 0x300308], level: SOFT },
            Layer { paint: Paint::Rain { n: 30, slant: 0.05, speed: 0.5 }, colours: [0xD81E2E, 0x7A0A1E], level: LIFT },
            Layer { paint: Paint::Motif { art: VAMPIRE, at: (0.6, 0.0), size: 0.24, n: 1, moves: Move::Float }, colours: [0xE8E4FF, 0xD81E2E], level: EMBLEM },
        ],
    ),
    // Arabella (Arctic Monkeys): a seventies paperback cover, the words as its caption at the foot.
    // Above, a planet on its orbit track and a small sun in a teal starfield; below, a desert highway
    // runs slowly to a rust horizon.
    song(
        "arabella",
        "arcticmonkeys",
        look(0xF2E3C6, 0x9FD6CC, 0x7DA8A2, 0xAF9D7E, 0x3A1A09, 0x7A2E0E, [0x2FB5A8, 0xC2571E, 0xF2E3C6], 0x050A0A, Air::Haze, Type::Retro),
        &[style(Kind::Swing)],
        &[style(Kind::Blocks)],
        Stage::Low,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x06222A, 0xC2571E], level: STEADY },
            Layer { paint: Paint::Stars { n: 110, drift: 0.004 }, colours: [0xF2E3C6, 0x6AD6C8], level: SOFT },
            Layer { paint: Paint::Sun { at: (-0.6, -0.5), r: 0.1, bands: 0 }, colours: [0xF2E3C6, 0x2FB5A8], level: STEADY },
            Layer { paint: Paint::Road { horizon: 0.3, speed: 0.04 }, colours: [0x2FB5A8, 0xC2571E], level: STEADY },
            Layer { paint: Paint::Motif { art: PLANET, at: (0.5, -0.45), size: 0.3, n: 1, moves: Move::Float }, colours: [0xE9C98A, 0x2FB5A8], level: EMBLEM },
        ],
    ),
    // denial (ptasinski, RJ Pasin): no words, a control room's warning. The words as a headline at
    // the top over fine scan lines in cold blue, and below them a chain-link fence of the closed
    // area in red, the no-entry sign on it and a pool of blue light beneath.
    song(
        "denial",
        "ptasinski",
        look(0x4A8AFF, 0xBFD4FF, 0x8597C5, 0xD187A6, 0x7A0A14, 0x7A0A14, [0x2A6BFF, 0xFF2A3A, 0x9FC0FF], 0x03050C, Air::Edge, Type::Heavy),
        &[style(Kind::Rush)],
        &[style(Kind::Echo)],
        Stage::High,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x030A24, 0x0A1E5A], level: STEADY },
            Layer { paint: Paint::Scan { gap: 0.02 }, colours: [0x2A6BFF, 0xFF2A3A], level: SOFT },
            Layer { paint: Paint::Light { at: (0.0, 0.7), r: 0.6 }, colours: [0x2A6BFF, 0x0A1E5A], level: STEADY },
            Layer { paint: Paint::Fence { top: 0.5, cell: 0.06 }, colours: [0xFF2A3A, 0x9FC0FF], level: SOFT },
            Layer { paint: Paint::Motif { art: NO_ENTRY, at: (0.0, 0.62), size: 0.22, n: 1, moves: Move::Still }, colours: [0xFF2A3A, 0xFFFFFF], level: EMBLEM },
        ],
    ),
    // 1 AM (Civ): a New York street at one in the morning, the words standing at the right. At the
    // left a sodium-orange street lamp lights two rows of black towers; a thin rain slants through
    // its cone and a clock reads one.
    song(
        "1am",
        "civ",
        look(0xFFA630, 0xE6D8C0, 0xB0A185, 0xFFA630, 0x140A02, 0x6A3A06, [0xFFA630, 0xFF6A00, 0xAFC8FF], 0x0A0804, Air::Grain, Type::Marker),
        &[style(Kind::FollowFocus)],
        &[style(Kind::Prism)],
        Stage::High,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.75 }, colours: [0x0A0A14, 0x7A3A08], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.95, height: 0.4, seed: 11 }, colours: [0xFFA630, 0x120C06], level: STEADY },
            Layer { paint: Paint::Beams { n: 1, from: Edge::Top, spread: 0.3, sweep: 0.0 }, colours: [0xFFA630, 0xFF7A00], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.7, -0.1), r: 0.5 }, colours: [0xFFA630, 0x5A2A04], level: STEADY },
            Layer { paint: Paint::Rain { n: 36, slant: 0.15, speed: 1.0 }, colours: [0xAFC8FF, 0x5A6A8A], level: Level { intro: 0.5, verse: 0.5, build: 0.7, chorus: 1.0, solo: 0.8, outro: 0.5 } },
            Layer { paint: Paint::Motif { art: CLOCK, at: (-0.7, 0.05), size: 0.2, n: 1, moves: Move::Still }, colours: [0xFFA630, 0xFFF4E0], level: EMBLEM },
        ],
    ),
    // Discord (The Living Tombstone): Eurobeat, in neon. Broad magenta and green bands slide slowly
    // across the whole screen, ribbons of plasma wave under a field of stars, two lasers sweep from
    // the corner, and a unicorn floats in the top corner; the chorus brings the ribbons up.
    song(
        "discord",
        "thelivingtombstone",
        look(0xC8FF5A, 0xFFE0FA, 0xC595C2, 0xFF2BD6, 0x12021A, 0x6A0A5A, [0xFF2BD6, 0x9BFF2B, 0x2BF0FF], 0x0A0210, Air::Clear, Type::Bold),
        &[style(Kind::Tide)],
        &[style(Kind::Prism)],
        Stage::Whole,
        Exit::Closer,
        &[
            Layer { paint: Paint::Stripes { n: 6, angle: 0.5, speed: 0.012 }, colours: [0xFF2BD6, 0x9BFF2B], level: Level { intro: 0.9, verse: 0.3, build: 0.5, chorus: 0.7, solo: 1.0, outro: 0.4 } },
            Layer { paint: Paint::Stars { n: 90, drift: 0.008 }, colours: [0xFFFFFF, 0x2BF0FF], level: STEADY },
            Layer { paint: Paint::Ribbons { n: 4, y: 0.3, waves: 2.0, speed: 0.05 }, colours: [0x2BF0FF, 0xFF2BD6], level: Level { intro: 0.8, verse: 0.4, build: 0.6, chorus: 1.2, solo: 1.0, outro: 0.5 } },
            Layer { paint: Paint::Lasers { n: 2, at: (-0.95, -0.95), spread: 1.0, sweep: 0.05 }, colours: [0x9BFF2B, 0xFF2BD6], level: SOFT },
            Layer { paint: Paint::Motif { art: UNICORN, at: (-0.82, -0.6), size: 0.18, n: 1, moves: Move::Float }, colours: [0xFFE0FA, 0xFF2BD6], level: EMBLEM },
        ],
    ),
];

/// A vampire under a thin ring of moonlight.
const VAMPIRE: &[Mark] = &[
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.04, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F9DB}", at: (0.0, 0.0), size: 1.7, turn: 0.0, ink: Ink::Main },
];

/// A planet on its orbit track.
const PLANET: &[Mark] = &[
    Mark::Line { pts: &[(1.7, 0.0), (1.47, 0.22), (0.85, 0.39), (0.0, 0.45), (-0.85, 0.39), (-1.47, 0.22), (-1.7, 0.0), (-1.47, -0.22), (-0.85, -0.39), (0.0, -0.45), (0.85, -0.39), (1.47, -0.22), (1.7, 0.0)], width: 0.02, ink: Ink::Second },
    Mark::Glyph { text: "\u{1FA90}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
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
