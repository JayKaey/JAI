//! Songs of Sir's Focus playlist drawn by the scene kit, group G (`party_scenes`).

use super::*;

const SOFT: Level = Level { intro: 0.9, verse: 0.45, build: 0.6, chorus: 0.8, solo: 1.0, outro: 0.5 };
const LIFT: Level = Level { intro: 0.25, verse: 0.3, build: 0.7, chorus: 1.3, solo: 1.0, outro: 0.2 };

pub(super) const SONGS: [Song; 5] = [
    // Crimson moonlight behind a castle seen through rain and darkening edges.
    song(
        "dracula",
        "tameimpala",
        look(0xFF4A5A, 0xE8E4FF, 0xA99FBD, 0xCF859E, 0x5A0A18, 0x5A0A18, [0xD81E2E, 0x7A0A1E, 0xE8E4FF], 0x0A0306, Air::Haze, Type::Brush),
        &[style(Kind::Echo), style(Kind::FollowFocus)],
        &[style(Kind::Prism), style(Kind::Hinge)],
        Stage::Column,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x14020A, 0x7A0A1E], level: SOFT },
            Layer { paint: Paint::Stars { n: 60, drift: 0.002 }, colours: [0xE8E4FF, 0xFF3A4A], level: SOFT },
            Layer { paint: Paint::Sun { at: (0.6, 0.0), r: 0.26, bands: 0 }, colours: [0xD81E2E, 0x7A0A1E], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.6, 0.0), n: 12, turn: -0.01 }, colours: [0xAF1328, 0x632547], level: PEAKS },
            Layer { paint: Paint::Castle { horizon: 0.92, height: 0.5, seed: 3 }, colours: [0xA0142A, 0x070106], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.8, size: 0.3, speed: 0.03 }, colours: [0xB01028, 0x300308], level: SOFT },
            Layer { paint: Paint::Rain { n: 30, slant: 0.05, speed: 0.5 }, colours: [0xD81E2E, 0x7A0A1E], level: LIFT },
            layer(Paint::Set(Scenery::Pines), 0x942145, 0x1D0921, STEADY),
            Layer { paint: Paint::Vignette { reach: 0.47 }, colours: [0x190518, 0x000000], level: STEADY },
        ],
    ),
    // A starry paperback sky over the desert highway, striped in ochre and teal.
    song(
        "arabella",
        "arcticmonkeys",
        look(0xF2E3C6, 0x9FD6CC, 0x7DA8A2, 0xAF9D7E, 0x3A1A09, 0x7A2E0E, [0x2FB5A8, 0xC2571E, 0xF2E3C6], 0x050A0A, Air::Haze, Type::Retro),
        &[style(Kind::Swing), style(Kind::Script)],
        &[style(Kind::Blocks), style(Kind::Glide)],
        Stage::Band,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x06222A, 0xC2571E], level: STEADY },
            Layer { paint: Paint::Stars { n: 110, drift: 0.004 }, colours: [0xF2E3C6, 0x6AD6C8], level: SOFT },
            Layer { paint: Paint::Wedge { n: 4, at: (1.0, -0.82) }, colours: [0xE2A158, 0x2FB5A8], level: PEAKS },
            Layer { paint: Paint::Sun { at: (-0.6, -0.5), r: 0.1, bands: 0 }, colours: [0xF2E3C6, 0x2FB5A8], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.34, height: 0.5, rough: 0.36, speed: 0.025, rows: 3 }, colours: [0xD68750, 0x592634], level: STEADY },
            Layer { paint: Paint::Road { horizon: 0.3, speed: 0.04 }, colours: [0x2FB5A8, 0xC2571E], level: STEADY },
            layer(Paint::Set(Scenery::Stars), 0xFFBA63, 0x75DCD9, ALWAYS),
        ],
    ),
    // Crimson security beams sweep the fence within a blue surveillance screen.
    song(
        "denial",
        "ptasinski",
        look(0x4A8AFF, 0xBFD4FF, 0x8597C5, 0xD187A6, 0x7A0A14, 0x7A0A14, [0x2A6BFF, 0xFF2A3A, 0x9FC0FF], 0x03050C, Air::Edge, Type::Heavy),
        &[style(Kind::Rush), style(Kind::Hinge)],
        &[style(Kind::Echo), style(Kind::Ticker), style(Kind::FollowFocus)],
        Stage::Band,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x030A24, 0x0A1E5A], level: STEADY },
            Layer { paint: Paint::Scan { gap: 0.02 }, colours: [0x2A6BFF, 0xFF2A3A], level: SOFT },
            Layer { paint: Paint::Light { at: (0.0, 0.7), r: 0.6 }, colours: [0x2A6BFF, 0x0A1E5A], level: STEADY },
            Layer { paint: Paint::Lasers { n: 7, at: (0.68, 0.99), spread: 1.6, sweep: 0.024 }, colours: [0xFF2A3A, 0x971125], level: STEADY },
            Layer { paint: Paint::Fence { top: 0.5, cell: 0.06 }, colours: [0xFF2A3A, 0x9FC0FF], level: SOFT },
            layer(Paint::Set(Scenery::Girders), 0x6C9BF2, 0xFF2239, STEADY),
            Layer { paint: Paint::Frame { rim: Rim::Ticks, inset: 0.04 }, colours: [0xA0BEFF, 0xFF2035], level: STEADY },
        ],
    ),
    // Streetlights diffuse in rain along the foot of a starry skyline.
    song(
        "1am",
        "civ",
        look(0xFFA630, 0xE6D8C0, 0xB0A185, 0xFFA630, 0x140A02, 0x6A3A06, [0xFFA630, 0xFF6A00, 0xAFC8FF], 0x0A0804, Air::Grain, Type::Marker),
        &[style(Kind::FollowFocus), style(Kind::Flex)],
        &[style(Kind::Prism), style(Kind::NeonSign)],
        Stage::Band,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.75 }, colours: [0x0A0A14, 0x7A3A08], level: STEADY },
            Layer { paint: Paint::Stars { n: 65, drift: 0.001 }, colours: [0xFFE3AE, 0x9DAADE], level: BARE },
            Layer { paint: Paint::Skyline { horizon: 0.95, height: 0.4, seed: 11 }, colours: [0xFFA630, 0x120C06], level: STEADY },
            Layer { paint: Paint::Beams { n: 1, from: Edge::Top, spread: 0.3, sweep: 0.0 }, colours: [0xFFA630, 0xFF7A00], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.7, -0.1), r: 0.5 }, colours: [0xFFA630, 0x5A2A04], level: STEADY },
            Layer { paint: Paint::Fog { n: 5, y: 0.77, size: 0.32, speed: 0.033 }, colours: [0xE6832C, 0x22334D], level: STEADY },
            Layer { paint: Paint::Rain { n: 36, slant: 0.15, speed: 1.0 }, colours: [0xAFC8FF, 0x5A6A8A], level: Level { intro: 0.5, verse: 0.5, build: 0.7, chorus: 1.0, solo: 0.8, outro: 0.5 } },
            layer(Paint::Set(Scenery::Blinds), 0xFFB663, 0x683626, STEADY),
        ],
    ),
    // Plasma and neon laser trails above a fast magenta grid.
    song(
        "discord",
        "thelivingtombstone",
        look(0xC8FF5A, 0xFFE0FA, 0xC595C2, 0xFF2BD6, 0x12021A, 0x6A0A5A, [0xFF2BD6, 0x9BFF2B, 0x2BF0FF], 0x0A0210, Air::Clear, Type::Bold),
        &[style(Kind::Ticker), style(Kind::Tide), style(Kind::Glide)],
        &[style(Kind::Prism), style(Kind::Spiral), style(Kind::Constellation)],
        Stage::Whole,
        Exit::Closer,
        &[
            Layer { paint: Paint::Stripes { n: 6, angle: 0.5, speed: 0.012 }, colours: [0xFF2BD6, 0x9BFF2B], level: Level { intro: 0.9, verse: 0.3, build: 0.5, chorus: 0.7, solo: 1.0, outro: 0.4 } },
            Layer { paint: Paint::Stars { n: 90, drift: 0.008 }, colours: [0xFFFFFF, 0x2BF0FF], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.57, speed: 0.14, cells: 14 }, colours: [0xE340FF, 0x2CFFC8], level: STEADY },
            Layer { paint: Paint::Lasers { n: 2, at: (-0.81, 0.66), spread: 1.0, sweep: 0.05 }, colours: [0x9BFF2B, 0xFF2BD6], level: SOFT },
            Layer { paint: Paint::Scan { gap: 0.019 }, colours: [0x9D3AC7, 0x27B894], level: PEAKS },
            layer(Paint::Set(Scenery::Waves), 0x24FFE0, 0xFF30CB, ALWAYS),
        ],
    ),
];
