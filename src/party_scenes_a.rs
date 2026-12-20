//! Songs of Sir's Focus playlist drawn by the scene kit, group A (`party_scenes`).

#[allow(unused_imports)]
use super::*;

/// Hardly there before the chorus, full in it and in the break.
const LATE: Level = Level { intro: 0.2, verse: 0.1, build: 0.5, chorus: 0.9, solo: 1.0, outro: 0.2 };
/// Strongest where nothing is sung: the intro, the break and the end.
const BARE: Level = Level { intro: 1.0, verse: 0.35, build: 0.4, chorus: 0.3, solo: 1.0, outro: 1.0 };
/// Fully there in every part of the song.
const ALWAYS: Level = Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9 };

pub(super) const SONGS: [Song; 2] = [
    // Crab Rave (Noisestorm): under a neon sea, the words in the water above the sand. Shafts of
    // light fall through a rippling surface, a few bubbles rise, and a row of crabs stands on the
    // sea floor, swaying. It has no words: its loudness tells a drop.
    song(
        "crabrave",
        "noisestorm",
        look(0xFF5A3C, 0xFFC4A8, 0xB57F97, 0xFF3D6E, 0x12051A, 0x7A1E3C, [0xFF3D6E, 0x7B2CFF, 0x00E5FF], 0x05020A, Air::Clear, Type::Heavy),
        &[style(Kind::Tide)],
        &[style(Kind::Prism)],
        Stage::High,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x1E0840, 0x0B3A52], level: STEADY },
            Layer { paint: Paint::Surface { shafts: 7 }, colours: [0x00E5FF, 0xFF3D6E], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 12, size: 0.012, speed: -0.04, sway: 0.5 }, colours: [0x9FF7FF, 0x00E5FF], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, 0.95), r: 0.6 }, colours: [0xFF3D6E, 0x1E0840], level: BARE },
            Layer { paint: Paint::Motif { art: CRAB, at: (0.0, 0.78), size: 0.17, n: 5, moves: Move::Sway }, colours: [0xFF5A3C, 0xFFD23F], level: ALWAYS },
            Layer { paint: Paint::Vignette { reach: 0.6 }, colours: [0x1E0840, 0x000000], level: STEADY },
        ],
    ),
    // The Chain (Fleetwood Mac): dusk in a warm haze, the words on the right. A band of great
    // links hangs along the left edge, two hairlines run with it, a pool of ember light under it,
    // and in the bass line at the end beams of light come up from below.
    song(
        "thechain",
        "fleetwoodmac",
        look(0xFFB347, 0xF2E3C6, 0xAF9F89, 0xDC9A72, 0x5A2A0C, 0x5A2A0C, [0xC2410C, 0x7C2D12, 0xF59E0B], 0x080503, Air::Haze, Type::Serif),
        &[style(Kind::Hinge)],
        &[style(Kind::Flex)],
        Stage::Right,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x1A0B2E, 0x8A2E10], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.7, 0.2), r: 0.8 }, colours: [0xC2410C, 0x3B1F0E], level: STEADY },
            Layer { paint: Paint::Fog { n: 5, y: 0.6, size: 0.3, speed: 0.03 }, colours: [0xC2410C, 0xF2E3C6], level: BARE },
            Layer { paint: Paint::Rules { n: 2, at: -0.86, gap: 0.08, across: false }, colours: [0xF2E3C6, 0xC2410C], level: STEADY },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Bottom, spread: 0.6, sweep: 0.05 }, colours: [0xF59E0B, 0xFFB347], level: LATE },
            Layer { paint: Paint::Motif { art: CHAIN, at: (-0.78, -0.4), size: 0.5, n: 1, moves: Move::Sway }, colours: [0xFFB347, 0xF2E3C6], level: ALWAYS },
            Layer { paint: Paint::Vignette { reach: 0.5 }, colours: [0x1A0B2E, 0x000000], level: STEADY },
        ],
    ),
];

const CRAB: &[Mark] = &[Mark::Glyph { text: "\u{1F980}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// A chain of links hanging down, a link of light about its foot.
const CHAIN: &[Mark] = &[
    Mark::Glyph { text: "\u{26D3}", at: (0.0, -0.1), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.95), r: 0.22, width: 0.05, ink: Ink::Second },
];
