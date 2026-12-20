//! Songs of Sir's Focus playlist drawn by the scene kit, group B (`party_scenes`).

use super::*;

/// Hardly there before the chorus, full in it and in the break.
const LATE: Level = Level { intro: 0.2, verse: 0.1, build: 0.5, chorus: 0.9, solo: 1.0, outro: 0.2 };
/// Strongest where nothing is sung: the intro, the break and the end.
const BARE: Level = Level { intro: 1.0, verse: 0.35, build: 0.4, chorus: 0.3, solo: 1.0, outro: 1.0 };
/// Fully there in every part of the song.
const ALWAYS: Level = Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9 };

pub(super) const SONGS: [Song; 5] = [
    // Dirty Deeds Done Dirt Cheap (AC/DC): film noir on a wet night street, the words in a
    // cinema's picture between its black bars. Telephone wires cross the teal sky, a street lamp
    // pools amber on the left, rain falls steady, mist lies on the cobbles, and a phone booth
    // glows on the right.
    song(
        "dirtydeedsdonedirtcheap",
        "acdc",
        look(0x4DF0E0, 0xC4D2DE, 0xC4D2DE, 0xC2789A, 0x6B1030, 0x6B1030, [0xE0245E, 0x2EC4B6, 0xFFC857], 0x04070A, Air::Edge, Type::Heavy),
        &[style(Kind::Stomp)],
        &[style(Kind::Poster)],
        Stage::Cinema,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x08121C, 0x1B3A4A], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.6, -0.1), r: 0.6 }, colours: [0xFFC857, 0x6A4A18], level: STEADY },
            Layer { paint: Paint::Rules { n: 3, at: -0.62, gap: 0.07, across: true }, colours: [0x5A8A9A, 0x2A4A5A], level: STEADY },
            Layer { paint: Paint::Fog { n: 3, y: 0.7, size: 0.4, speed: 0.02 }, colours: [0x2EC4B6, 0x1B3A4A], level: BARE },
            Layer { paint: Paint::Rain { n: 90, slant: 0.15, speed: 1.2 }, colours: [0xD8F4FF, 0x6FB0C8], level: STEADY },
            Layer { paint: Paint::Motif { art: BOOTH, at: (0.86, 0.1), size: 0.26, n: 1, moves: Move::Still }, colours: [0xFFC857, 0xE0245E], level: ALWAYS },
            Layer { paint: Paint::Letterbox, colours: [0xE0245E, 0x000000], level: STEADY },
            Layer { paint: Paint::Vignette { reach: 0.45 }, colours: [0x04121A, 0x000000], level: STEADY },
        ],
    ),
    // It's a Long Way to the Top (AC/DC): a road to the horizon at dusk, the words in the sky above
    // it. The road runs to a pool of last light, stars come out above, a highland mist rolls over
    // it in the bagpipe breaks, and a crown hangs on the right.
    song(
        "itsalongwaytothetop",
        "acdc",
        look(0xFF9E5E, 0xE8D5F2, 0xAB98BE, 0xB792DB, 0x4B1E6B, 0x4B1E6B, [0xFF7B54, 0xB05CFF, 0xFFC24D], 0x07040C, Air::Haze, Type::Bold),
        &[style(Kind::Rush)],
        &[style(Kind::Flex)],
        Stage::High,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.62 }, colours: [0x1E0B3A, 0xFF7B54], level: STEADY },
            Layer { paint: Paint::Stars { n: 60, drift: 0.002 }, colours: [0xFFFFFF, 0xD7B8FF], level: BARE },
            Layer { paint: Paint::Light { at: (0.0, 0.3), r: 0.7 }, colours: [0xFFC24D, 0xFF7B54], level: STEADY },
            Layer { paint: Paint::Road { horizon: 0.3, speed: 0.04 }, colours: [0xFFC24D, 0xFF7B54], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.55, size: 0.4, speed: 0.05 }, colours: [0xE0D0FF, 0x8A6AB0], level: Level { intro: 0.3, verse: 0.1, build: 0.2, chorus: 0.1, solo: 1.4, outro: 0.7 } },
            Layer { paint: Paint::Motif { art: CROWN, at: (0.7, 0.55), size: 0.16, n: 1, moves: Move::Still }, colours: [0xFFC24D, 0xFF7B54], level: ALWAYS },
        ],
    ),
    // Shoot to Thrill (AC/DC): a stage of crossed beams, the words low under them. Beams of
    // yellow and cream fall from above and rise from below and cross in the haze over a ring of
    // bulbs along the edge, and a bullseye hangs on the wall in the corner.
    song(
        "shoottothrill",
        "acdc",
        look(0xFFE94D, 0xFFE3B0, 0xB59F85, 0xE63946, 0xFFF8E8, 0x7A1020, [0xE63946, 0xFFE94D, 0x3DDCFF], 0x0A0305, Air::Edge, Type::Sign),
        &[style(Kind::Ticker)],
        &[style(Kind::Prism)],
        Stage::Low,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x2A0A18, 0x7A1A2E], level: STEADY },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Top, spread: 0.7, sweep: 0.04 }, colours: [0xFFE94D, 0xFFF8E8], level: STEADY },
            Layer { paint: Paint::Beams { n: 2, from: Edge::Bottom, spread: 0.6, sweep: 0.03 }, colours: [0xFFE94D, 0xFFF8E8], level: LATE },
            Layer { paint: Paint::Fog { n: 4, y: 0.0, size: 0.5, speed: 0.03 }, colours: [0xE63946, 0x2A0A18], level: BARE },
            Layer { paint: Paint::Frame { rim: Rim::Bulbs, inset: 0.04 }, colours: [0xFFE94D, 0xE63946], level: STEADY },
            Layer { paint: Paint::Motif { art: BULLSEYE, at: (0.72, -0.32), size: 0.14, n: 1, moves: Move::Still }, colours: [0xE63946, 0xFFFFFF], level: ALWAYS },
        ],
    ),
    // Rock N Roll Train (AC/DC): a night train, the words riding its rails. A steam engine
    // stands far on the left over a low ridge, smoke rolling slowly back under a sky of stars,
    // a moon on the right, and two rails run under the words.
    song(
        "rocknrolltrain",
        "acdc",
        look(0xBFE3FF, 0xD9E4EE, 0x98A6B4, 0xFF7A1A, 0x1A0E04, 0x5A2A08, [0xFF7A1A, 0x3D7BFF, 0xFFD39A], 0x04070C, Air::Grain, Type::Heavy),
        &[style(Kind::Rush)],
        &[style(Kind::Flex)],
        Stage::Low,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x08102A, 0x2A4A82], level: STEADY },
            Layer { paint: Paint::Stars { n: 90, drift: 0.02 }, colours: [0xFFFFFF, 0x9FC4FF], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.7, -0.5), r: 0.1, bands: 0 }, colours: [0xDDE8FF, 0x6A8AC8], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.42, height: 0.2, rough: 0.5, speed: 0.02, rows: 2 }, colours: [0x16243C, 0x050A12], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: -0.15, size: 0.45, speed: 0.1 }, colours: [0xF0F4FF, 0x8A9AB8], level: ALWAYS },
            Layer { paint: Paint::Rules { n: 2, at: 0.84, gap: 0.05, across: true }, colours: [0xFFA040, 0x6FA0FF], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Ember, n: 10, size: 0.011, speed: -0.15, sway: 0.5 }, colours: [0xFF7A1A, 0xFFD39A], level: LATE },
            Layer { paint: Paint::Motif { art: TRAIN, at: (-0.62, 0.02), size: 0.26, n: 1, moves: Move::Still }, colours: [0xFF7A1A, 0xFFD39A], level: ALWAYS },
        ],
    ),
    // Detroit Rock City (KISS): Motor City at dusk, the words on a stencil line along its horizon. A
    // skyline on the left under a brown smog and a red sun, a freeway's lane lines along the
    // foot, and a car radio glowing in the sky.
    song(
        "detroitrockcity",
        "kiss",
        look(0xFF3B3B, 0xF2F5FF, 0xE0E4F0, 0xFFFFFF, 0x10131A, 0x7A1414, [0xFF3B3B, 0xFFE9A8, 0x3D7BFF], 0x06070B, Air::Edge, Type::Wide),
        &[style(Kind::Stomp)],
        &[style(Kind::Poster)],
        Stage::Low,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x0C1020, 0x8A3A20], level: STEADY },
            Layer { paint: Paint::Sun { at: (-0.4, -0.35), r: 0.17, bands: 0 }, colours: [0xFF5030, 0x8A3A20], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.02, height: 0.4, seed: 3 }, colours: [0x141A2A, 0xFFE9A8], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: -0.1, size: 0.35, speed: 0.04 }, colours: [0x7A5040, 0x2A2028], level: BARE },
            Layer { paint: Paint::Rules { n: 3, at: 0.86, gap: 0.05, across: true }, colours: [0xFFE9A8, 0x6A2A20], level: STEADY },
            Layer { paint: Paint::Beams { n: 2, from: Edge::Bottom, spread: 0.5, sweep: 0.03 }, colours: [0xFFF2C8, 0xFFE9A8], level: LATE },
            Layer { paint: Paint::Motif { art: RADIO, at: (0.7, -0.45), size: 0.18, n: 1, moves: Move::Still }, colours: [0xFF3B3B, 0xFFE9A8], level: ALWAYS },
        ],
    ),
];

/// A phone booth, its roof and door lit from within, a receiver in it.
const BOOTH: &[Mark] = &[
    Mark::Line { pts: &[(-0.7, 1.0), (-0.7, -0.9), (0.7, -0.9), (0.7, 1.0)], width: 0.07, ink: Ink::Second },
    Mark::Line { pts: &[(-0.7, 1.0), (0.7, 1.0)], width: 0.07, ink: Ink::Second },
    Mark::Line { pts: &[(0.0, -0.9), (0.0, 1.0)], width: 0.03, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F4DE}", at: (0.0, 0.05), size: 1.0, turn: 0.0, ink: Ink::Main },
];

/// A crown, a light under it.
const CROWN: &[Mark] = &[
    Mark::Oval { at: (0.0, 0.1), r: (1.0, 0.8), turn: 0.0, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F451}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
];

/// A bullseye on a ring.
const BULLSEYE: &[Mark] = &[
    Mark::Glyph { text: "\u{1F3AF}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 1.1, width: 0.05, ink: Ink::Light },
];

/// A steam locomotive, its lamp beaming.
const TRAIN: &[Mark] = &[
    Mark::Oval { at: (0.9, 0.0), r: (0.35, 0.35), turn: 0.0, ink: Ink::Light },
    Mark::Glyph { text: "\u{1F682}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
];

/// A car radio and its dial.
const RADIO: &[Mark] = &[
    Mark::Glyph { text: "\u{1F4FB}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 1.15, width: 0.05, ink: Ink::Second },
];
