//! Songs of Sir's Focus playlist drawn by the scene kit, group B (`party_scenes`).

use super::*;

pub(super) const SONGS: [Song; 5] = [
    // A rain-soaked skyline lit by sodium windows and a wash of red down the street.
    song(
        "dirtydeedsdonedirtcheap",
        "acdc",
        look(0x4DF0E0, 0xC4D2DE, 0xC4D2DE, 0xC2789A, 0x6B1030, 0x6B1030, [0xE0245E, 0x2EC4B6, 0xFFC857], 0x04070A, Air::Edge, Type::Heavy),
        &[style(Kind::Stomp), style(Kind::Slant)],
        &[style(Kind::Poster), style(Kind::Ticker)],
        Stage::Cinema,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x08121C, 0x1B3A4A], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.6, -0.1), r: 0.6 }, colours: [0xFFC857, 0x6A4A18], level: STEADY },
            Layer { paint: Paint::Rules { n: 3, at: -0.62, gap: 0.07, across: true }, colours: [0x5A8A9A, 0x2A4A5A], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.54, height: 0.63, seed: 39 }, colours: [0xFFBD55, 0x004D59], level: STEADY },
            Layer { paint: Paint::Fog { n: 3, y: 0.7, size: 0.4, speed: 0.02 }, colours: [0x2EC4B6, 0x1B3A4A], level: BARE },
            Layer { paint: Paint::Light { at: (0.72, 0.48), r: 0.55 }, colours: [0xF03564, 0x6A184A], level: PEAKS },
            Layer { paint: Paint::Rain { n: 90, slant: 0.15, speed: 1.2 }, colours: [0xD8F4FF, 0x6FB0C8], level: STEADY },
            layer(Paint::Set(Scenery::Water { reflection: -0.68, horizon: 0.54 }), 0xFFBE56, 0xEB1C47, ALWAYS),
            Layer { paint: Paint::Letterbox, colours: [0xE0245E, 0x000000], level: STEADY },
            Layer { paint: Paint::Vignette { reach: 0.45 }, colours: [0x04121A, 0x000000], level: STEADY },
        ],
    ),
    // A road climbs to the last light through four layers of highland peaks.
    song(
        "itsalongwaytothetop",
        "acdc",
        look(0xFF9E5E, 0xE8D5F2, 0xAB98BE, 0xB792DB, 0x4B1E6B, 0x4B1E6B, [0xFF7B54, 0xB05CFF, 0xFFC24D], 0x07040C, Air::Haze, Type::Bold),
        &[style(Kind::Glide), style(Kind::Rush)],
        &[style(Kind::Flex), style(Kind::Hinge)],
        Stage::Band,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.62 }, colours: [0x1E0B3A, 0xFF7B54], level: STEADY },
            Layer { paint: Paint::Stars { n: 60, drift: 0.002 }, colours: [0xFFFFFF, 0xD7B8FF], level: BARE },
            Layer { paint: Paint::Light { at: (0.0, 0.3), r: 0.7 }, colours: [0xFFC24D, 0xFF7B54], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.0, 0.24), n: 11, turn: 0.016 }, colours: [0xFFB450, 0xE8422D], level: LATE },
            Layer { paint: Paint::Ridge { horizon: 0.32, height: 0.51, rough: 0.64, speed: 0.018, rows: 4 }, colours: [0xFFB051, 0x5C3155], level: STEADY },
            Layer { paint: Paint::Road { horizon: 0.3, speed: 0.04 }, colours: [0xFFC24D, 0xFF7B54], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.55, size: 0.4, speed: 0.05 }, colours: [0xE0D0FF, 0x8A6AB0], level: Level { intro: 0.3, verse: 0.1, build: 0.2, chorus: 0.1, solo: 1.4, outro: 0.7 } },
            layer(Paint::Set(Scenery::Pines), 0xBB7DB4, 0x210B31, STEADY),
        ],
    ),
    // Crossed spotlights between the overhead rig and the front row.
    song(
        "shoottothrill",
        "acdc",
        look(0xFFE94D, 0xFFE3B0, 0xB59F85, 0xE63946, 0xFFF8E8, 0x7A1020, [0xE63946, 0xFFE94D, 0x3DDCFF], 0x0A0305, Air::Edge, Type::Sign),
        &[style(Kind::Ticker), style(Kind::Slant)],
        &[style(Kind::Stomp), style(Kind::Prism), style(Kind::FollowFocus)],
        Stage::Band,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x2A0A18, 0x7A1A2E], level: STEADY },
            Layer { paint: Paint::Truss { lamps: 6 }, colours: [0xFFD767, 0xFFEAC1], level: STEADY },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Top, spread: 0.7, sweep: 0.04 }, colours: [0xFFE94D, 0xFFF8E8], level: STEADY },
            Layer { paint: Paint::Beams { n: 2, from: Edge::Bottom, spread: 0.6, sweep: 0.03 }, colours: [0xFFE94D, 0xFFF8E8], level: LATE },
            Layer { paint: Paint::Fog { n: 4, y: 0.0, size: 0.5, speed: 0.03 }, colours: [0xE63946, 0x2A0A18], level: BARE },
            layer(Paint::Set(Scenery::Spotlights), 0xFFE55A, 0xFF303C, STEADY),
            Layer { paint: Paint::Crowd { n: 44, height: 0.12 }, colours: [0x7E1F14, 0x120608], level: PEAKS },
            Layer { paint: Paint::Frame { rim: Rim::Bulbs, inset: 0.04 }, colours: [0xFFE94D, 0xE63946], level: STEADY },
        ],
    ),
    // The rails pass a moonlit town with a headlight glowing through the steam.
    song(
        "rocknrolltrain",
        "acdc",
        look(0xBFE3FF, 0xD9E4EE, 0x98A6B4, 0xFF7A1A, 0x1A0E04, 0x5A2A08, [0xFF7A1A, 0x3D7BFF, 0xFFD39A], 0x04070C, Air::Grain, Type::Heavy),
        &[style(Kind::Rush), style(Kind::Ticker), style(Kind::Glide)],
        &[style(Kind::Flex), style(Kind::Blocks)],
        Stage::Band,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x08102A, 0x2A4A82], level: STEADY },
            Layer { paint: Paint::Stars { n: 90, drift: 0.02 }, colours: [0xFFFFFF, 0x9FC4FF], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.7, -0.5), r: 0.1, bands: 0 }, colours: [0xDDE8FF, 0x6A8AC8], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.26, height: 0.24, seed: 8 }, colours: [0xFFA646, 0x232B45], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.42, height: 0.2, rough: 0.5, speed: 0.02, rows: 2 }, colours: [0x16243C, 0x050A12], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.74, 0.17), r: 0.58 }, colours: [0xFFD589, 0xF55016], level: PEAKS },
            Layer { paint: Paint::Fog { n: 6, y: -0.15, size: 0.45, speed: 0.1 }, colours: [0xF0F4FF, 0x8A9AB8], level: ALWAYS },
            Layer { paint: Paint::Fall { shape: Shape::Ember, n: 10, size: 0.011, speed: -0.15, sway: 0.5 }, colours: [0xFF7A1A, 0xFFD39A], level: LATE },
            layer(Paint::Set(Scenery::Rails), 0xFFC480, 0x7AB5FF, ALWAYS),
        ],
    ),
    // Detroit from the freeway, a copper sun behind the towers.
    song(
        "detroitrockcity",
        "kiss",
        look(0xFF3B3B, 0xF2F5FF, 0xE0E4F0, 0xFFFFFF, 0x10131A, 0x7A1414, [0xFF3B3B, 0xFFE9A8, 0x3D7BFF], 0x06070B, Air::Edge, Type::Wide),
        &[style(Kind::Stomp), style(Kind::Glide)],
        &[style(Kind::Poster), style(Kind::Rush)],
        Stage::Band,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x0C1020, 0x8A3A20], level: STEADY },
            Layer { paint: Paint::Sun { at: (-0.4, -0.35), r: 0.17, bands: 0 }, colours: [0xFF5030, 0x8A3A20], level: STEADY },
            Layer { paint: Paint::Rays { at: (-0.4, -0.35), n: 14, turn: -0.009 }, colours: [0xFF673C, 0xFFA447], level: PEAKS },
            Layer { paint: Paint::Skyline { horizon: 0.02, height: 0.4, seed: 3 }, colours: [0x141A2A, 0xFFE9A8], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: -0.1, size: 0.35, speed: 0.04 }, colours: [0x7A5040, 0x2A2028], level: BARE },
            Layer { paint: Paint::Road { horizon: 0.06, speed: 0.12 }, colours: [0xFF5244, 0xFFCA75], level: STEADY },
            Layer { paint: Paint::Beams { n: 2, from: Edge::Bottom, spread: 0.5, sweep: 0.03 }, colours: [0xFFF2C8, 0xFFE9A8], level: LATE },
            layer(Paint::Set(Scenery::Streetlights { horizon: 0.06 }), 0xFF9142, 0x33B7BF, ALWAYS),
        ],
    ),
];
