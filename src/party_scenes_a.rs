//! Songs of Sir's Focus playlist drawn by the scene kit, group A (`party_scenes`).

use super::*;

pub(super) const SONGS: [Song; 2] = [
    // Neon currents trace the ripples of a coral seabed below the shafts of light.
    song(
        "crabrave",
        "noisestorm",
        look(0xFF5A3C, 0xFFC4A8, 0xB57F97, 0xFF3D6E, 0x12051A, 0x7A1E3C, [0xFF3D6E, 0x7B2CFF, 0x00E5FF], 0x05020A, Air::Clear, Type::Heavy),
        &[style(Kind::Tide), style(Kind::Glide)],
        &[style(Kind::Prism), style(Kind::Stardust), style(Kind::Constellation)],
        Stage::Band,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x1E0840, 0x0B3A52], level: STEADY },
            Layer { paint: Paint::Surface { shafts: 7 }, colours: [0x00E5FF, 0xFF3D6E], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 12, size: 0.012, speed: -0.04, sway: 0.5 }, colours: [0x9FF7FF, 0x00E5FF], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, 0.95), r: 0.6 }, colours: [0xFF3D6E, 0x1E0840], level: BARE },
            Layer { paint: Paint::Ridge { horizon: 0.96, height: 0.24, rough: 0.12, speed: 0.025, rows: 3 }, colours: [0xFF8956, 0x4D1647], level: STEADY },
            Layer { paint: Paint::Ribbons { n: 3, y: 0.76, waves: 2.4, speed: 0.14 }, colours: [0x00E5FF, 0xFF4876], level: PEAKS },
            layer(Paint::Set(Scenery::Reef), 0xFF5856, 0x10E6FA, ALWAYS),
            Layer { paint: Paint::Vignette { reach: 0.6 }, colours: [0x1E0840, 0x000000], level: STEADY },
        ],
    ),
    // An amber mountain pass behind a wire fence. The bass break lights the valley.
    song(
        "thechain",
        "fleetwoodmac",
        look(0xFFB347, 0xF2E3C6, 0xAF9F89, 0xDC9A72, 0x5A2A0C, 0x5A2A0C, [0xC2410C, 0x7C2D12, 0xF59E0B], 0x080503, Air::Haze, Type::Serif),
        &[style(Kind::Hinge), style(Kind::Script)],
        &[style(Kind::Flex), style(Kind::Poster)],
        Stage::Column,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x1A0B2E, 0x8A2E10], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.7, 0.2), r: 0.8 }, colours: [0xC2410C, 0x3B1F0E], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.86, height: 0.45, rough: 0.22, speed: 0.012, rows: 4 }, colours: [0xFFB347, 0x51203F], level: STEADY },
            Layer { paint: Paint::Fog { n: 5, y: 0.6, size: 0.3, speed: 0.03 }, colours: [0xC2410C, 0xF2E3C6], level: BARE },
            Layer { paint: Paint::Rules { n: 2, at: -0.86, gap: 0.08, across: false }, colours: [0xF2E3C6, 0xC2410C], level: STEADY },
            Layer { paint: Paint::Fence { top: 0.64, cell: 0.18 }, colours: [0xCA8641, 0x442236], level: BARE },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Bottom, spread: 0.6, sweep: 0.05 }, colours: [0xF59E0B, 0xFFB347], level: LATE },
            layer(Paint::Set(Scenery::Bridge), 0xFFC469, 0xCC5026, ALWAYS),
            Layer { paint: Paint::Vignette { reach: 0.5 }, colours: [0x1A0B2E, 0x000000], level: STEADY },
        ],
    ),
];
