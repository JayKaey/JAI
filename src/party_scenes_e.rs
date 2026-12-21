//! Songs of Sir's Focus playlist drawn by the scene kit, group E (`party_scenes`).

use super::*;

pub(super) const SONGS: [Song; 6] = [
    // A pastel monitor with diagonal bands, pink and mint traces, and drifting glitter.
    song(
        "ohno",
        "marina",
        look(0xFF7AC8, 0xBFF5E0, 0xA5B0BD, 0xFF5FA8, 0x14081A, 0x2A9D8F, [0xFF5FA8, 0x7FFFD4, 0xB48CFF], 0x0A0610, Air::Clear, Type::Wide),
        &[style(Kind::Prism)],
        &[style(Kind::Stardust)],
        Stage::Whole,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x2A0E3A, 0x0E3A34], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.7, -0.5), r: 0.8 }, colours: [0xFF5FA8, 0x3A1030], level: STEADY },
            Layer { paint: Paint::Light { at: (0.7, 0.55), r: 0.8 }, colours: [0x7FFFD4, 0x0E3A34], level: STEADY },
            Layer { paint: Paint::Stripes { n: 4, angle: 0.73, speed: 0.014 }, colours: [0xAA386B, 0x227D74], level: STEADY },
            Layer { paint: Paint::Dots { size: 0.1 }, colours: [0x7FFFD4, 0xFF5FA8], level: LATE },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 12, size: 0.014, speed: 0.07, sway: 0.4 }, colours: [0xFFB8EC, 0xB8FFE8], level: STEADY },
            Layer { paint: Paint::Rules { n: 5, at: -0.82, gap: 0.065, across: false }, colours: [0xFF79C6, 0x72FED3], level: PEAKS },
            Layer { paint: Paint::Scan { gap: 0.02 }, colours: [0xFF5FA8, 0x7FFFD4], level: ALWAYS },
        ],
    ),
    // Bands of apricot and blue cross the low sun behind green hills.
    song(
        "youmakemydreams",
        "darylhall",
        look(0xFFD84A, 0xFFFFFF, 0xB6C7EC, 0xFF7A3C, 0x1A0A00, 0x1B3C9A, [0x3C8CFF, 0xFFD84A, 0xFF6FA8], 0x04081A, Air::Haze, Type::Retro),
        &[style(Kind::Flex)],
        &[style(Kind::Flex)],
        Stage::Band,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.65 }, colours: [0x16318A, 0x3C8CFF], level: STEADY },
            Layer { paint: Paint::Fog { n: 5, y: -0.45, size: 0.3, speed: 0.025 }, colours: [0xFFFFFF, 0x8AB4FF], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.55, 0.5), r: 0.18, bands: 0 }, colours: [0xFFD84A, 0xFF9A3C], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.55, 0.5), n: 12, turn: 0.03 }, colours: [0xFFD84A, 0xFF9A3C], level: LATE },
            Layer { paint: Paint::Ribbons { n: 5, y: 0.32, waves: 0.72, speed: 0.07 }, colours: [0xFFBA60, 0x84E5FF], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.72, height: 0.2, rough: 0.0, speed: 0.01, rows: 3 }, colours: [0x4CB86A, 0x0E3A1A], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 10, size: 0.02, speed: 0.04, sway: 0.5 }, colours: [0xFF6FA8, 0xFFD84A], level: STEADY },
        ],
    ),
    // Green and red lasers fan through blue smoke above a tiled dance floor.
    song(
        "dontstopthemusic",
        "rihanna",
        look(0x39FFB0, 0xE8FFF6, 0x99BDB0, 0xFF2D55, 0xFFFFFF, 0x0A5A44, [0x39FFB0, 0xFF2D55, 0x2D8CFF], 0x040808, Air::Edge, Type::Narrow),
        &[style(Kind::Ticker)],
        &[style(Kind::Prism)],
        Stage::Band,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.85 }, colours: [0x040808, 0x0A2A22], level: STEADY },
            Layer { paint: Paint::Truss { lamps: 7 }, colours: [0x26DEAD, 0xFF2D55], level: STEADY },
            Layer { paint: Paint::Lasers { n: 6, at: (0.0, 0.16), spread: 1.6, sweep: 0.04 }, colours: [0x39FFB0, 0xFF2D55], level: Level { intro: 0.6, verse: 0.5, build: 0.8, chorus: 1.0, solo: 1.0, outro: 0.4 } },
            Layer { paint: Paint::Light { at: (0.0, 0.1), r: 0.7 }, colours: [0x2D8CFF, 0x0A2A22], level: STEADY },
            Layer { paint: Paint::Fog { n: 5, y: 0.07, size: 0.54, speed: 0.045 }, colours: [0x276CEF, 0x4855BA], level: PEAKS },
            Layer { paint: Paint::Grid { horizon: 0.2, speed: 0.0, cells: 8 }, colours: [0x39FFB0, 0xFF2D55], level: BARE },
        ],
    ),
    // Light breaks through a colonnade floating in golden clouds.
    song(
        "lockedoutofheaven",
        "brunomars",
        look(0xFFD36A, 0xFFF3D6, 0xC5B493, 0xE0A030, 0x1A1000, 0x2A3A6A, [0xFFF3D6, 0xFFB347, 0x7FA8FF], 0x06070E, Air::Clear, Type::Wide),
        &[style(Kind::Recoil)],
        &[style(Kind::Prism)],
        Stage::Band,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x3A5AA0, 0xFFD36A], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, 0.65), r: 0.7 }, colours: [0xFFF3D6, 0xFFB347], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.0, 0.51), n: 13, turn: 0.012 }, colours: [0xFFE291, 0xEB813C], level: PEAKS },
            Layer { paint: Paint::Arches { n: 5, height: 0.61 }, colours: [0xFFCD67, 0x39263E], level: STEADY },
            Layer { paint: Paint::Fog { n: 7, y: 0.5, size: 0.4, speed: 0.04 }, colours: [0xFFD36A, 0x6A7AA8], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 10, size: 0.012, speed: -0.04, sway: 0.3 }, colours: [0xFFF3D6, 0xFFB347], level: LATE },
            Layer { paint: Paint::Vignette { reach: 0.4 }, colours: [0x06070E, 0x000000], level: STEADY },
        ],
    ),
    // A candy sunset reflected along three rolling breakers and a pink shoreline.
    song(
        "cakebytheocean",
        "dnce",
        look(0xFFE066, 0xFFE4F2, 0xFFE4F2, 0xFF4FA0, 0x1A0610, 0x1AA89A, [0xFF7A3C, 0xFF4FA0, 0x22E0D0], 0x120808, Air::Clear, Type::Marker),
        &[style(Kind::Tide)],
        &[style(Kind::Poster)],
        Stage::Column,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x3A0A30, 0xFF7A3C], level: STEADY },
            Layer { paint: Paint::Sun { at: (-0.45, 0.2), r: 0.22, bands: 0 }, colours: [0xFFE066, 0xFF4FA0], level: STEADY },
            Layer { paint: Paint::Fog { n: 5, y: 0.45, size: 0.4, speed: 0.03 }, colours: [0xFFB8D8, 0xFF7A3C], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.72, height: 0.25, rough: 0.0, speed: 0.028, rows: 3 }, colours: [0xFFE18F, 0x174C68], level: STEADY },
            Layer { paint: Paint::Ribbons { n: 2, y: 0.68, waves: 2.5, speed: 0.04 }, colours: [0x22E0D0, 0xFF4FA0], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 10, size: 0.02, speed: 0.05, sway: 0.5 }, colours: [0xFF4FA0, 0xFFE066], level: STEADY },
            Layer { paint: Paint::Rules { n: 2, at: 0.9, gap: 0.035, across: true }, colours: [0xFF7EAB, 0xFFE598], level: BARE },
        ],
    ),
    // A violet disco floor and looping pink bands of light under falling petals.
    song(
        "loveyoulikealovesong",
        "selenagomez",
        look(0xFF6AE6, 0xF2D4FF, 0xB697CD, 0xB04CFF, 0x10041A, 0x5A1A8A, [0xB04CFF, 0xFF4FB8, 0x4C8CFF], 0x080412, Air::Grain, Type::Bold),
        &[style(Kind::Prism)],
        &[style(Kind::Prism)],
        Stage::Column,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x2A0A4A, 0x10041A], level: STEADY },
            Layer { paint: Paint::Light { at: (0.5, 0.4), r: 0.7 }, colours: [0xB04CFF, 0x4A1A6A], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.35, speed: 0.065, cells: 8 }, colours: [0xA643D9, 0xFF74DE], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 10, size: 0.024, speed: 0.05, sway: 0.4 }, colours: [0xFF4FB8, 0xF2D4FF], level: STEADY },
            Layer { paint: Paint::Wedge { n: 5, at: (1.0, -0.6) }, colours: [0xAA59F5, 0xFF82D8], level: PEAKS },
            Layer { paint: Paint::Vignette { reach: 0.4 }, colours: [0x10041A, 0x000000], level: STEADY },
        ],
    ),
];
