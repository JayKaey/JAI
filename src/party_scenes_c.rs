//! Songs of Sir's Focus playlist drawn by the scene kit, group C (`party_scenes`).

use super::*;

pub(super) const SONGS: [Song; 6] = [
    // A red overprint on a photocopied flyer, torn across the bottom by the crowd.
    song(
        "blitzkriegbop",
        "ramones",
        look(0xFFFFFF, 0xCACAC4, 0xCACAC4, 0xCB746C, 0xFFFFFF, 0x7A120C, [0xFFFFFF, 0xE8261C, 0x8C8C88], 0x050505, Air::Grain, Type::Narrow),
        &[style(Kind::Slant), style(Kind::Recoil)],
        &[style(Kind::Poster), style(Kind::Stomp)],
        Stage::Whole,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x2A2A2A, 0x0A0A0A], level: STEADY },
            Layer { paint: Paint::Stripes { n: 10, angle: 0.35, speed: 0.01 }, colours: [0x6A6A66, 0x111111], level: Level { intro: 0.5, verse: 0.3, build: 0.5, chorus: 0.7, solo: 0.6, outro: 0.3 } },
            Layer { paint: Paint::Wedge { n: 3, at: (-1.0, -0.84) }, colours: [0xE8261C, 0x3B1618], level: PEAKS },
            Layer { paint: Paint::Dots { size: 0.05 }, colours: [0xFFFFFF, 0x888888], level: STEADY },
            Layer { paint: Paint::Rules { n: 3, at: 0.7, gap: 0.055, across: true }, colours: [0xF2E4C9, 0xDE231B], level: STEADY },
            layer(Paint::Set(Scenery::Paper), 0xEBD6A9, 0xF32B19, ALWAYS),
            Layer { paint: Paint::Crowd { n: 18, height: 0.2 }, colours: [0x0A0A0A, 0x2A2A2A], level: STEADY },
        ],
    ),
    // Warm and cold stage light split down a seam, with rain in the side beams.
    song(
        "shouldistayorshouldigo",
        "theclash",
        look(0xFF5442, 0xF4D8D0, 0x92CEC4, 0x14B8AA, 0x021412, 0x7A1E16, [0xFF5442, 0x14B8AA, 0xFFE9B0], 0x040608, Air::Edge, Type::Marker),
        &[style(Kind::Swing), style(Kind::Hinge)],
        &[style(Kind::Echo), style(Kind::Slant)],
        Stage::Column,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x06161A, 0x0A2A2C], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.6, 0.0), r: 0.9 }, colours: [0x14B8AA, 0x0A2A2C], level: STEADY },
            Layer { paint: Paint::Light { at: (0.85, 0.1), r: 0.9 }, colours: [0xFF5442, 0x6A1810], level: STEADY },
            Layer { paint: Paint::Rules { n: 2, at: 0.3, gap: 0.03, across: false }, colours: [0xFFE9B0, 0x14B8AA], level: STEADY },
            Layer { paint: Paint::Stripes { n: 3, angle: -0.24, speed: 0.006 }, colours: [0x0B6977, 0x7B221A], level: STEADY },
            Layer { paint: Paint::Beams { n: 2, from: Edge::Right, spread: 0.5, sweep: 0.04 }, colours: [0xFF5442, 0xFFE9B0], level: LATE },
            Layer { paint: Paint::Rain { n: 54, slant: -0.36, speed: 0.47 }, colours: [0xA3E5F0, 0xFF604F], level: BARE },
            Layer { paint: Paint::Fog { n: 3, y: 0.7, size: 0.35, speed: 0.03 }, colours: [0x14B8AA, 0x0F3A3C], level: BARE },
            layer(Paint::Set(Scenery::Curtains), 0x21DBCB, 0xFF5039, STEADY),
        ],
    ),
    // The suburbs beyond a skate park fence, printed in hot pink and cyan.
    song(
        "thekidsarentalright",
        "offspring",
        look(0xFFE600, 0xFFC8E4, 0xE59CC4, 0xE0187A, 0xFFFFFF, 0x7A0A44, [0xFFE600, 0xE0187A, 0x2EC4FF], 0x12040C, Air::Haze, Type::Bold),
        &[style(Kind::Recoil), style(Kind::Slant)],
        &[style(Kind::Poster), style(Kind::Prism)],
        Stage::Column,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.95 }, colours: [0x8A0A50, 0x12040C], level: STEADY },
            Layer { paint: Paint::Stripes { n: 6, angle: -0.5, speed: 0.01 }, colours: [0xFF2D95, 0x5A0A3A], level: Level { intro: 1.2, verse: 1.2, build: 1.3, chorus: 1.4, solo: 1.3, outro: 1.0 } },
            Layer { paint: Paint::Dots { size: 0.07 }, colours: [0xFFE600, 0xFF2D95], level: Level { intro: 0.6, verse: 0.6, build: 0.7, chorus: 0.9, solo: 0.8, outro: 0.5 } },
            Layer { paint: Paint::Light { at: (-0.6, 0.1), r: 0.55 }, colours: [0xFFE600, 0x7A0A44], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.82, height: 0.61, seed: 27 }, colours: [0xFFE047, 0x1B1235], level: PEAKS },
            Layer { paint: Paint::Fence { top: 0.56, cell: 0.22 }, colours: [0x2EC4FF, 0x35143B], level: STEADY },
            layer(Paint::Set(Scenery::Ink), 0xFF238B, 0xFFE335, STEADY),
        ],
    ),
    // A seventies sleeve with a striped sun, curved bands and a halftone screen.
    song(
        "feelitstill",
        "portugaltheman",
        look(0xFFC83D, 0xF2E6C8, 0x91CDB8, 0xE8501C, 0xFFF2D6, 0x7A2E0C, [0xE8501C, 0xFFC83D, 0x1FA39A], 0x0A0604, Air::Haze, Type::Retro),
        &[style(Kind::Flex), style(Kind::Ticker)],
        &[style(Kind::Swing), style(Kind::Prism), style(Kind::Poster)],
        Stage::Whole,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x2A1030, 0x0E0610], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.65, -0.56), r: 0.26, bands: 5 }, colours: [0xFFCE55, 0xEF5725], level: STEADY },
            Layer { paint: Paint::Wedge { n: 6, at: (-1.0, 1.0) }, colours: [0xB8481A, 0x178A82], level: STEADY },
            Layer { paint: Paint::Rules { n: 5, at: 0.8, gap: 0.04, across: true }, colours: [0xE8501C, 0x1FA39A], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.65, -0.56), n: 10, turn: 0.015 }, colours: [0xFFCB58, 0x42B2AB], level: PEAKS },
            Layer { paint: Paint::Dots { size: 0.08 }, colours: [0xFFC83D, 0xE8501C], level: LATE },
            layer(Paint::Set(Scenery::Record), 0xE69452, 0x21B5B4, STEADY),
        ],
    ),
    // A red theatre floor catches gold glitter above a silhouette of the audience.
    song(
        "gossip",
        "maneskin",
        look(0xFF3D5A, 0xF4C6CE, 0xC78894, 0xD4A537, 0x1A0008, 0x6E0A1E, [0xFF2D55, 0xFFD36B, 0xFFFFFF], 0x120206, Air::Grain, Type::Wide),
        &[style(Kind::Ticker), style(Kind::Flex)],
        &[style(Kind::Echo), style(Kind::NeonSign), style(Kind::FollowFocus)],
        Stage::Whole,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x3A0010, 0x1A0408], level: STEADY },
            Layer { paint: Paint::Truss { lamps: 6 }, colours: [0xFFD36B, 0xFFFFFF], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, 0.8), r: 0.6 }, colours: [0xFF2D55, 0x3A0010], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.67, size: 0.48, speed: 0.035 }, colours: [0xAF1042, 0xFF8A31], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 10, size: 0.014, speed: -0.05, sway: 0.4 }, colours: [0xD4A537, 0xFFE9A8], level: LATE },
            layer(Paint::Set(Scenery::Film), 0xFFAE52, 0xFF355E, ALWAYS),
            Layer { paint: Paint::Crowd { n: 38, height: 0.19 }, colours: [0xFD4355, 0x0D0411], level: STEADY },
        ],
    ),
    // A foundry at night. Furnace light climbs through the steelwork.
    song(
        "feedthemachine",
        "poormanspoison",
        look(0xFFB03B, 0xE8D3A8, 0xB99F71, 0xB79064, 0x4A2408, 0x4A2408, [0xFF7A18, 0xC8873A, 0x3FA7A0], 0x0C0704, Air::Grain, Type::Sign),
        &[style(Kind::Blocks), style(Kind::Hinge)],
        &[style(Kind::Stomp), style(Kind::Slant)],
        Stage::Column,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.85 }, colours: [0x1A0C04, 0x7A3A10], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.5, 0.1), r: 0.7 }, colours: [0xFF7A18, 0x4A2408], level: STEADY },
            Layer { paint: Paint::Truss { lamps: 4 }, colours: [0xB67D44, 0x197C73], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.55, speed: 0.03, cells: 10 }, colours: [0xC8873A, 0x3A2410], level: BARE },
            Layer { paint: Paint::Beams { n: 4, from: Edge::Bottom, spread: 0.7, sweep: 0.032 }, colours: [0xF39945, 0xB94F21], level: LATE },
            Layer { paint: Paint::Fog { n: 6, y: 0.3, size: 0.3, speed: 0.04 }, colours: [0xC8873A, 0x3A2410], level: BARE },
            Layer { paint: Paint::Fall { shape: Shape::Ember, n: 10, size: 0.011, speed: -0.1, sway: 0.3 }, colours: [0xFF7A18, 0xFFD39A], level: LATE },
            layer(Paint::Set(Scenery::Furnaces), 0xFF9227, 0xB9966F, ALWAYS),
        ],
    ),
];
