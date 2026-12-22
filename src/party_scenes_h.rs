//! Songs of Sir's Focus playlist drawn by the scene kit, group H (`party_scenes`).

use super::*;

const SOFT: Level = Level { intro: 0.6, verse: 0.3, build: 0.5, chorus: 0.8, solo: 0.9, outro: 0.4 };

pub(super) const SONGS: [Song; 6] = [
    // Searchlights comb the smoke above a dark city framed in widescreen.
    song(
        "bombsaway",
        "shotgunwilly",
        look(0xFF4A3C, 0xFFD2C4, 0xBE877D, 0xED8180, 0x5E0C14, 0x5E0C14, [0xFF3B30, 0xFFC93C, 0x8A1020], 0x0A0304, Air::Grain, Type::Marker),
        &[style(Kind::Blocks), style(Kind::Rush), style(Kind::Poster)],
        &[style(Kind::Recoil), style(Kind::Slant)],
        Stage::Cinema,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x3A0A10, 0xC4202A], level: STEADY },
            Layer { paint: Paint::Stars { n: 77, drift: -0.002 }, colours: [0xFAF2D8, 0xBFD5E3], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.72, height: 0.46, seed: 61 }, colours: [0xEEBA50, 0x161F2D], level: STEADY },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Bottom, spread: 0.9, sweep: 0.05 }, colours: [0xFFE9B0, 0xFFC93C], level: Level { intro: 0.9, verse: 0.8, build: 1.0, chorus: 1.3, solo: 1.3, outro: 0.8 } },
            Layer { paint: Paint::Fog { n: 6, y: 0.6, size: 0.32, speed: 0.04 }, colours: [0x6A1A1E, 0xFF7A4A], level: Level { intro: 0.5, verse: 0.4, build: 0.6, chorus: 0.8, solo: 0.9, outro: 0.5 } },
            Layer { paint: Paint::Fall { shape: Shape::Ember, n: 10, size: 0.02, speed: -0.1, sway: 0.5 }, colours: [0xFFC93C, 0xFF3B30], level: SOFT },
            layer(Paint::Set(Scenery::Spotlights), 0xFFB343, 0xFA531F, ALWAYS),
            Layer { paint: Paint::Letterbox, colours: [0xFFC93C, 0x0A0304], level: STEADY },
        ],
    ),
    // A gold colonnade above a green tiled floor, edged with ruled ledger lines.
    song(
        "marriedtothebag",
        "shotgunwilly",
        look(0xFFD84A, 0xCFEFC0, 0x8EB588, 0x7FBA85, 0x0F3D1E, 0x0F3D1E, [0x2ECC71, 0xFFD84A, 0x0E5A2A], 0x020A05, Air::Haze, Type::Wide),
        &[style(Kind::Flex), style(Kind::Prism)],
        &[style(Kind::Ticker), style(Kind::Poster)],
        Stage::Column,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x0B4A22, 0x1C8C46], level: STEADY },
            Layer { paint: Paint::Arches { n: 6, height: 0.91 }, colours: [0xB98A37, 0x0C2E20], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.45, speed: 0.04, cells: 12 }, colours: [0x2ECC71, 0x0E5A2A], level: SOFT },
            Layer { paint: Paint::Light { at: (-0.55, 0.05), r: 0.5 }, colours: [0xFFD84A, 0x0F5A2A], level: STEADY },
            Layer { paint: Paint::Rules { n: 3, at: -0.81, gap: 0.06, across: false }, colours: [0xFFD84A, 0x28A967], level: PEAKS },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 22, size: 0.035, speed: 0.12, sway: 0.4 }, colours: [0xFFD84A, 0xC99A1E], level: Level { intro: 0.4, verse: 0.4, build: 0.7, chorus: 1.2, solo: 1.0, outro: 0.4 } },
            layer(Paint::Set(Scenery::Confetti), 0xFFE585, 0x82FFAE, ALWAYS),
        ],
    ),
    // Fluorescent light falls through vertical blinds in a green waiting room.
    song(
        "warteliste",
        "waifujackson",
        look(0xB6F2C8, 0xE6F7EC, 0xA1C1AC, 0x8FD9A8, 0x0A1A10, 0x1E4A33, [0x9FE8B8, 0xE8FFF0, 0x5CBF8A], 0x040A07, Air::Edge, Type::Narrow),
        &[style(Kind::Glide), style(Kind::Ticker)],
        &[style(Kind::Echo), style(Kind::Hinge)],
        Stage::Column,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x1A3326, 0x0A1A10], level: STEADY },
            Layer { paint: Paint::Truss { lamps: 4 }, colours: [0xE8FFF0, 0x9FE8B8], level: SOFT },
            Layer { paint: Paint::Light { at: (-0.6, -0.33), r: 0.68 }, colours: [0xB6F2C8, 0x439688], level: PEAKS },
            Layer { paint: Paint::Scan { gap: 0.012 }, colours: [0x9FE8B8, 0x1E4A33], level: STEADY },
            layer(Paint::Set(Scenery::Blinds), 0x66F7CB, 0x2C8A83, ALWAYS),
        ],
    ),
    // Cocoa and caramel bands cross a dotted print under floating crumbs.
    song(
        "nutellaficker",
        "waifujackson",
        look(0xFFE2B8, 0xEBCFA8, 0xC9A47C, 0xA87D5B, 0xFFF1DC, 0x3A1D0C, [0xC8742F, 0xFFF1DC, 0x5A2A10], 0x070302, Air::Haze, Type::Retro),
        &[style(Kind::Poster), style(Kind::Swing)],
        &[style(Kind::Prism), style(Kind::Blocks), style(Kind::Flex)],
        Stage::Band,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x5A3318, 0xD8944E], level: STEADY },
            Layer { paint: Paint::Wedge { n: 4, at: (1.0, -0.77) }, colours: [0xB56634, 0xF0AC57], level: STEADY },
            Layer { paint: Paint::Dots { size: 0.06 }, colours: [0x8A5A2E, 0xC8894A], level: SOFT },
            Layer { paint: Paint::Light { at: (0.0, -0.35), r: 0.55 }, colours: [0xF0C27B, 0x8A5A2E], level: STEADY },
            Layer { paint: Paint::Stripes { n: 5, angle: -0.49, speed: 0.003 }, colours: [0x481C12, 0x945935], level: PEAKS },
            Layer { paint: Paint::Fall { shape: Shape::Drop, n: 12, size: 0.05, speed: 0.1, sway: 0.0 }, colours: [0x6B3A1E, 0x3A1D0C], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 8, size: 0.04, speed: 0.1, sway: 0.4 }, colours: [0xC8894A, 0xFFE2B8], level: SOFT },
            layer(Paint::Set(Scenery::Ripples), 0xEE9531, 0xFFE2A3, ALWAYS),
        ],
    ),
    // Glacial blue currents curl through shafts of light and suspended ice.
    song(
        "coolfresh",
        "julienbam",
        look(0x7DF3FF, 0xD7FBF0, 0x8BBCBB, 0x00B8D9, 0x02161C, 0x07566B, [0x00E5FF, 0xB6FFB0, 0xFFF04D], 0x02080B, Air::Clear, Type::Wide),
        &[style(Kind::Blocks), style(Kind::Glide)],
        &[style(Kind::Flex), style(Kind::Tide)],
        Stage::Column,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.85 }, colours: [0x0A6C86, 0x03222C], level: STEADY },
            Layer { paint: Paint::Surface { shafts: 7 }, colours: [0xBDF6FF, 0x00E5FF], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.7, -0.5), r: 0.18, bands: 0 }, colours: [0xFFF04D, 0xB6FFB0], level: STEADY },
            Layer { paint: Paint::Ribbons { n: 4, y: 0.71, waves: 2.8, speed: 0.08 }, colours: [0xBDF6FF, 0x1397D1], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 60, size: 0.018, speed: -0.14, sway: 0.5 }, colours: [0x9FF7FF, 0x00E5FF], level: Level { intro: 0.8, verse: 0.8, build: 1.0, chorus: 1.4, solo: 1.0, outro: 0.6 } },
            Layer { paint: Paint::Fall { shape: Shape::Leaf, n: 6, size: 0.04, speed: 0.06, sway: 0.9 }, colours: [0xB6FFB0, 0x4CC38A], level: STEADY },
            layer(Paint::Set(Scenery::Facets), 0x9AFFFF, 0x48ADFC, STEADY),
            Layer { paint: Paint::Vignette { reach: 0.54 }, colours: [0x08375A, 0x000000], level: STEADY },
        ],
    ),
    // A folded rose corner and a double margin on ruled writing paper.
    song(
        "tutunsleid",
        "julienbam",
        look(0xFFB3C7, 0xFFE0E8, 0xC59BA7, 0xE8799A, 0x1A0A10, 0x5C2A3C, [0xFF9EB8, 0xFFFFFF, 0xFFC2A8], 0x0B0508, Air::Haze, Type::Brush),
        &[style(Kind::FollowFocus), style(Kind::Script)],
        &[style(Kind::Echo), style(Kind::Glide)],
        Stage::Column,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x5A1F36, 0xE0708F], level: STEADY },
            Layer { paint: Paint::Wedge { n: 2, at: (-1.0, 0.82) }, colours: [0xAE6172, 0x734966], level: BARE },
            Layer { paint: Paint::Rules { n: 9, at: -0.65, gap: 0.17, across: true }, colours: [0xFFE0E8, 0xE8799A], level: SOFT },
            Layer { paint: Paint::Light { at: (0.2, -0.2), r: 0.7 }, colours: [0xFF9EB8, 0xE8799A], level: STEADY },
            Layer { paint: Paint::Fog { n: 3, y: 0.5, size: 0.3, speed: 0.03 }, colours: [0xFF9EB8, 0xE8799A], level: SOFT },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 20, size: 0.03, speed: 0.08, sway: 0.8 }, colours: [0xFFB3C7, 0xFFE0E8], level: STEADY },
            Layer { paint: Paint::Rules { n: 2, at: -0.61, gap: 0.025, across: false }, colours: [0xFFB8C6, 0xDB7D99], level: STEADY },
            layer(Paint::Set(Scenery::Paper), 0xFFD9C9, 0xED7092, STEADY),
        ],
    ),
];
