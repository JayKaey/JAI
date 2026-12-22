//! Songs of Sir's Focus playlist drawn by the scene kit, group F (`party_scenes`).

use super::*;

const SOFT: Level = Level { intro: 0.8, verse: 0.4, build: 0.6, chorus: 0.9, solo: 1.0, outro: 0.6 };

pub(super) const SONGS: [Song; 6] = [
    // A rose sunrise in the lilac mist between rolling hills and falling petals.
    song(
        "cupid",
        "fiftyfifty",
        look(0xFF8FC8, 0xE3C8FF, 0xBFA2EB, 0xFF6FB5, 0x1A0A24, 0x8A3F8F, [0xFF8FC8, 0xB9A0FF, 0xFFD1E8], 0x0E0814, Air::Haze, Type::Serif),
        &[style(Kind::Constellation), style(Kind::Glide)],
        &[style(Kind::Flex), style(Kind::Swing)],
        Stage::Band,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.95 }, colours: [0x3A2060, 0xB0509A], level: STEADY },
            Layer { paint: Paint::Light { at: (0.6, 0.6), r: 0.55 }, colours: [0xFF8FC8, 0x7A3A8A], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.6, 0.58), r: 0.31, bands: 0 }, colours: [0xFFD8CC, 0xFB7CB4], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.98, height: 0.39, rough: 0.07, speed: 0.015, rows: 4 }, colours: [0xFFAEDD, 0x753D81], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.75, size: 0.4, speed: 0.025 }, colours: [0xB9A0FF, 0xFFB8DC], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 24, size: 0.03, speed: 0.08, sway: 0.8 }, colours: [0xFFB8DC, 0xFFFFFF], level: SOFT },
            layer(Paint::Set(Scenery::Reeds), 0xFFB7D2, 0xB45993, ALWAYS),
        ],
    ),
    // Red tail lights and turquoise offices beyond a wet city street.
    song(
        "attention",
        "charlieputh",
        look(0x3DF2E0, 0x9ADAD6, 0x72A2A4, 0xE63950, 0xFFF0F0, 0x7A1428, [0x3DF2E0, 0xE63950, 0x2A5A7A], 0x040A0C, Air::Edge, Type::Bold),
        &[style(Kind::FollowFocus), style(Kind::Ticker)],
        &[style(Kind::Echo), style(Kind::Glide)],
        Stage::Column,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x06222A, 0x4A1020], level: STEADY },
            Layer { paint: Paint::Light { at: (0.75, -0.1), r: 0.5 }, colours: [0x3DF2E0, 0x0B3A44], level: STEADY },
            Layer { paint: Paint::Light { at: (0.5, 0.5), r: 0.4 }, colours: [0xE63950, 0x4A1020], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.69, height: 0.81, seed: 56 }, colours: [0x5CDBCB, 0x062739], level: STEADY },
            Layer { paint: Paint::Road { horizon: 0.69, speed: 0.05 }, colours: [0xE63950, 0x39D6CA], level: PEAKS },
            Layer { paint: Paint::Rain { n: 80, slant: 0.1, speed: 0.7 }, colours: [0x9ADAD6, 0x3DF2E0], level: Level { intro: 0.7, verse: 0.7, build: 0.9, chorus: 1.3, solo: 1.0, outro: 0.6 } },
            Layer { paint: Paint::Fog { n: 4, y: 0.8, size: 0.35, speed: 0.03 }, colours: [0x1C4A58, 0x7A1428], level: STEADY },
            layer(Paint::Set(Scenery::Streetlights { horizon: 0.69 }), 0xFF3658, 0x50FFE2, STEADY),
        ],
    ),
    // Blue and gold spotlights cross above the packed stands of a night arena.
    song(
        "gods",
        "newjeans",
        look(0xFFD56A, 0xBBD2FF, 0x8BA5E0, 0xC9972B, 0x07122E, 0x1B3A8A, [0xFFD56A, 0x4A7CFF, 0xEAF2FF], 0x040612, Air::Clear, Type::Serif),
        &[style(Kind::Constellation), style(Kind::Poster)],
        &[style(Kind::Stomp), style(Kind::Prism)],
        Stage::Whole,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x0A1A5A, 0x2A4FB0], level: STEADY },
            Layer { paint: Paint::Stars { n: 100, drift: 0.002 }, colours: [0xFFFFFF, 0xBBD2FF], level: STEADY },
            Layer { paint: Paint::Truss { lamps: 6 }, colours: [0xFFD56A, 0x4A7CFF], level: Level { intro: 0.5, verse: 0.3, build: 0.6, chorus: 1.0, solo: 1.0, outro: 0.4 } },
            Layer { paint: Paint::Beams { n: 5, from: Edge::Bottom, spread: 1.24, sweep: 0.045 }, colours: [0xFFC64F, 0xADCFFF], level: PEAKS },
            layer(Paint::Set(Scenery::Seats), 0xFFD176, 0x6780FF, ALWAYS),
            Layer { paint: Paint::Crowd { n: 64, height: 0.26 }, colours: [0x334586, 0x090D1C], level: STEADY },
            Layer { paint: Paint::Vignette { reach: 0.5 }, colours: [0x0A1A5A, 0x040612], level: STEADY },
        ],
    ),
    // A grazing light catches three gold inlays and the veins of black marble.
    song(
        "luxury",
        "azealiabanks",
        look(0xFFC93C, 0xD9B66A, 0xAA8B45, 0xFFC93C, 0x120C00, 0x5C1033, [0xFF9A00, 0xFFF1B0, 0x5C1033], 0x080406, Air::Grain, Type::Wide),
        &[style(Kind::Poster), style(Kind::Glide)],
        &[style(Kind::NeonSign), style(Kind::Prism)],
        Stage::Band,
        Exit::Back,
        &[
            Layer { paint: Paint::Marble { veins: 7 }, colours: [0xFFC93C, 0x5C1033], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, -0.45), r: 0.5 }, colours: [0xFFC93C, 0x6A4A0A], level: STEADY },
            Layer { paint: Paint::Rules { n: 3, at: -0.83, gap: 0.05, across: true }, colours: [0xF5C254, 0xFFEAC1], level: STEADY },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Right, spread: 0.67, sweep: 0.02 }, colours: [0xFFCA67, 0xFAE7AF], level: PEAKS },
            layer(Paint::Set(Scenery::Facets), 0xFFCD6C, 0x9A6131, STEADY),
            Layer { paint: Paint::Vignette { reach: 0.45 }, colours: [0x1A1204, 0x080406], level: STEADY },
        ],
    ),
    // A burning skyline glows through drifting smoke and rising embers.
    song(
        "lettheworldburn",
        "chrisgrey",
        look(0xFFC08A, 0xE8A58A, 0xB1705D, 0xDA6261, 0xFFEFE0, 0x6A0A14, [0xE0182D, 0xFF6A00, 0xFFB347], 0x0C0303, Air::Haze, Type::Heavy),
        &[style(Kind::Stomp), style(Kind::Hinge)],
        &[style(Kind::Recoil), style(Kind::Poster)],
        Stage::Band,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x1A0306, 0xC8102E], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, 0.95), r: 0.8 }, colours: [0xFF6A00, 0x8A0A1E], level: STEADY },
            Layer { paint: Paint::Rays { at: (-0.42, 0.8), n: 13, turn: 0.013 }, colours: [0xFF6D05, 0xD72C12], level: PEAKS },
            Layer { paint: Paint::Skyline { horizon: 0.88, height: 0.63, seed: 79 }, colours: [0xFF8A19, 0x6E1710], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.55, size: 0.35, speed: 0.05 }, colours: [0x5A1010, 0xFF6A00], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Ember, n: 50, size: 0.022, speed: -0.16, sway: 0.7 }, colours: [0xFF8A2A, 0xFFB347], level: STEADY },
            layer(Paint::Set(Scenery::Fire), 0xFF3411, 0xFFC64D, ALWAYS),
        ],
    ),
    // A silver moon reflected in the still water below dark blue mountains.
    song(
        "shadow",
        "livingston",
        look(0xDCE6FF, 0x9AA6D6, 0x727CB0, 0x8C96E8, 0x080A1E, 0x2A2F7A, [0xAEB9FF, 0x4B4FD0, 0xE8EEFF], 0x04050C, Air::Edge, Type::Narrow),
        &[style(Kind::FollowFocus), style(Kind::Glide)],
        &[style(Kind::Echo), style(Kind::Constellation)],
        Stage::Column,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x0A0C2E, 0x2A2F7A], level: STEADY },
            Layer { paint: Paint::Stars { n: 70, drift: 0.002 }, colours: [0xFFFFFF, 0xAEB9FF], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.6, -0.55), r: 0.6 }, colours: [0xAEB9FF, 0x2A2F7A], level: Level { intro: 0.7, verse: 0.6, build: 0.8, chorus: 1.1, solo: 1.0, outro: 0.7 } },
            Layer { paint: Paint::Sun { at: (-0.6, -0.55), r: 0.2, bands: 0 }, colours: [0xEAF0FF, 0x8C96E8], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.88, height: 0.45, rough: 0.42, speed: 0.005, rows: 3 }, colours: [0xA6BFEF, 0x12183B], level: STEADY },
            Layer { paint: Paint::Fog { n: 7, y: 0.72, size: 0.35, speed: 0.03 }, colours: [0x4B4FD0, 0xAEB9FF], level: STEADY },
            layer(Paint::Set(Scenery::Water { reflection: -0.6, horizon: 0.76 }), 0xC8DCFF, 0x7497EB, ALWAYS),
            Layer { paint: Paint::Vignette { reach: 0.45 }, colours: [0x0A0C2E, 0x04050C], level: STEADY },
        ],
    ),
];
