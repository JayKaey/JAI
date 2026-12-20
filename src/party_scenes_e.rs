//! Songs of Sir's Focus playlist drawn by the scene kit, group E (`party_scenes`).

use super::*;

/// Hardly there before the chorus, full in it and in the break.
const LATE: Level = Level { intro: 0.2, verse: 0.1, build: 0.5, chorus: 0.9, solo: 1.0, outro: 0.2 };
/// Strongest where nothing is sung: the intro, the break and the end.
const BARE: Level = Level { intro: 1.0, verse: 0.35, build: 0.4, chorus: 0.3, solo: 1.0, outro: 1.0 };
/// Fully there in every part of the song.
const ALWAYS: Level = Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9 };

pub(super) const SONGS: [Song; 6] = [
    // Oh No! (MARINA): a pastel computer error. Two soft washes of pink and mint light stand in
    // the corners over a dot-matrix of light, scan lines roll slowly down the glass, glitter sinks, and
    // a gem floats free in the upper right like an icon that will not be closed.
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
            Layer { paint: Paint::Dots { size: 0.1 }, colours: [0x7FFFD4, 0xFF5FA8], level: LATE },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 12, size: 0.014, speed: 0.07, sway: 0.4 }, colours: [0xFFB8EC, 0xB8FFE8], level: STEADY },
            Layer { paint: Paint::Scan { gap: 0.02 }, colours: [0xFF5FA8, 0x7FFFD4], level: ALWAYS },
            Layer { paint: Paint::Motif { art: GEM, at: (0.72, -0.62), size: 0.1, n: 1, moves: Move::Still }, colours: [0xFF7AC8, 0x7FFFD4], level: ALWAYS },
        ],
    ),
    // You Make My Dreams (Daryl Hall & John Oates): an eighties daydream, the words high in its
    // blue sky. Soft white clouds drift, a low sun on the right sends out slow rays over rolling
    // green hills, petals hang in the air, and a rainbow arches on the left.
    song(
        "youmakemydreams",
        "darylhall",
        look(0xFFD84A, 0xFFFFFF, 0xB6C7EC, 0xFF7A3C, 0x1A0A00, 0x1B3C9A, [0x3C8CFF, 0xFFD84A, 0xFF6FA8], 0x04081A, Air::Haze, Type::Retro),
        &[style(Kind::Flex)],
        &[style(Kind::Flex)],
        Stage::High,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.65 }, colours: [0x16318A, 0x3C8CFF], level: STEADY },
            Layer { paint: Paint::Fog { n: 5, y: -0.45, size: 0.3, speed: 0.025 }, colours: [0xFFFFFF, 0x8AB4FF], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.55, 0.5), r: 0.18, bands: 0 }, colours: [0xFFD84A, 0xFF9A3C], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.55, 0.5), n: 12, turn: 0.03 }, colours: [0xFFD84A, 0xFF9A3C], level: LATE },
            Layer { paint: Paint::Ridge { horizon: 0.72, height: 0.2, rough: 0.0, speed: 0.01, rows: 3 }, colours: [0x4CB86A, 0x0E3A1A], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 10, size: 0.02, speed: 0.04, sway: 0.5 }, colours: [0xFF6FA8, 0xFFD84A], level: STEADY },
            Layer { paint: Paint::Motif { art: RAINBOW, at: (-0.55, 0.38), size: 0.3, n: 1, moves: Move::Still }, colours: [0xFFD84A, 0xFFFFFF], level: ALWAYS },
        ],
    ),
    // Don't Stop The Music (Rihanna): a dance floor of lit tiles, the words low over it. Green and
    // red lasers fan slowly from the ceiling, a pool of blue light on the floor, and one great note
    // hangs over the dance floor.
    song(
        "dontstopthemusic",
        "rihanna",
        look(0x39FFB0, 0xE8FFF6, 0x99BDB0, 0xFF2D55, 0xFFFFFF, 0x0A5A44, [0x39FFB0, 0xFF2D55, 0x2D8CFF], 0x040808, Air::Edge, Type::Narrow),
        &[style(Kind::Ticker)],
        &[style(Kind::Prism)],
        Stage::Low,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.85 }, colours: [0x040808, 0x0A2A22], level: STEADY },
            Layer { paint: Paint::Lasers { n: 6, at: (0.0, -1.1), spread: 1.6, sweep: 0.04 }, colours: [0x39FFB0, 0xFF2D55], level: Level { intro: 0.6, verse: 0.5, build: 0.8, chorus: 1.0, solo: 1.0, outro: 0.4 } },
            Layer { paint: Paint::Light { at: (0.0, 0.1), r: 0.7 }, colours: [0x2D8CFF, 0x0A2A22], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.2, speed: 0.0, cells: 8 }, colours: [0x39FFB0, 0xFF2D55], level: BARE },
            Layer { paint: Paint::Motif { art: NOTE, at: (0.0, -0.48), size: 0.14, n: 1, moves: Move::Still }, colours: [0x39FFB0, 0xFF2D55], level: ALWAYS },
        ],
    ),
    // Locked out of Heaven (Bruno Mars): the light of a keyhole in the clouds, the words high and
    // in the middle. A great keyhole of gold glows below them, gold clouds roll across it, motes of
    // light climb, and a small padlock hangs at its foot.
    song(
        "lockedoutofheaven",
        "brunomars",
        look(0xFFD36A, 0xFFF3D6, 0xC5B493, 0xE0A030, 0x1A1000, 0x2A3A6A, [0xFFF3D6, 0xFFB347, 0x7FA8FF], 0x06070E, Air::Clear, Type::Wide),
        &[style(Kind::Recoil)],
        &[style(Kind::Prism)],
        Stage::High,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x3A5AA0, 0xFFD36A], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, 0.65), r: 0.7 }, colours: [0xFFF3D6, 0xFFB347], level: STEADY },
            Layer { paint: Paint::Fog { n: 7, y: 0.5, size: 0.4, speed: 0.04 }, colours: [0xFFD36A, 0x6A7AA8], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 10, size: 0.012, speed: -0.04, sway: 0.3 }, colours: [0xFFF3D6, 0xFFB347], level: LATE },
            Layer { paint: Paint::Motif { art: KEYHOLE, at: (0.0, 0.72), size: 0.38, n: 1, moves: Move::Still }, colours: [0xFFD36A, 0xFFF3D6], level: ALWAYS },
            Layer { paint: Paint::Vignette { reach: 0.4 }, colours: [0x06070E, 0x000000], level: STEADY },
        ],
    ),
    // Cake By The Ocean (DNCE): a pastel beach at sunset, the words on the right. A plain soft sun
    // sinks on the left into a haze over slow candy waves, a few petals of confetti float down,
    // and a birthday cake floats on the sea.
    song(
        "cakebytheocean",
        "dnce",
        look(0xFFE066, 0xFFE4F2, 0xFFE4F2, 0xFF4FA0, 0x1A0610, 0x1AA89A, [0xFF7A3C, 0xFF4FA0, 0x22E0D0], 0x120808, Air::Clear, Type::Marker),
        &[style(Kind::Tide)],
        &[style(Kind::Poster)],
        Stage::Right,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x3A0A30, 0xFF7A3C], level: STEADY },
            Layer { paint: Paint::Sun { at: (-0.45, 0.2), r: 0.22, bands: 0 }, colours: [0xFFE066, 0xFF4FA0], level: STEADY },
            Layer { paint: Paint::Fog { n: 5, y: 0.45, size: 0.4, speed: 0.03 }, colours: [0xFFB8D8, 0xFF7A3C], level: STEADY },
            Layer { paint: Paint::Ribbons { n: 2, y: 0.68, waves: 2.5, speed: 0.04 }, colours: [0x22E0D0, 0xFF4FA0], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 10, size: 0.02, speed: 0.05, sway: 0.5 }, colours: [0xFF4FA0, 0xFFE066], level: STEADY },
            Layer { paint: Paint::Motif { art: CAKE, at: (-0.5, 0.76), size: 0.22, n: 1, moves: Move::Still }, colours: [0xFFE066, 0xFF4FA0], level: ALWAYS },
        ],
    ),
    // Love You Like A Love Song (Selena Gomez & The Scene): a love song on repeat, the words on the
    // left. A pool of purple neon on the right over a floor of grid lines, petals sinking slowly,
    // and the two reels of a tape turning in the glow.
    song(
        "loveyoulikealovesong",
        "selenagomez",
        look(0xFF6AE6, 0xF2D4FF, 0xB697CD, 0xB04CFF, 0x10041A, 0x5A1A8A, [0xB04CFF, 0xFF4FB8, 0x4C8CFF], 0x080412, Air::Grain, Type::Bold),
        &[style(Kind::Prism)],
        &[style(Kind::Prism)],
        Stage::Left,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x2A0A4A, 0x10041A], level: STEADY },
            Layer { paint: Paint::Light { at: (0.5, 0.4), r: 0.7 }, colours: [0xB04CFF, 0x4A1A6A], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 10, size: 0.024, speed: 0.05, sway: 0.4 }, colours: [0xFF4FB8, 0xF2D4FF], level: STEADY },
            Layer { paint: Paint::Vignette { reach: 0.4 }, colours: [0x10041A, 0x000000], level: STEADY },
            Layer { paint: Paint::Motif { art: TAPE, at: (0.5, 0.4), size: 0.6, n: 1, moves: Move::Still }, colours: [0xFF6AE6, 0xB04CFF], level: ALWAYS },
        ],
    ),
];

/// A gem with a ring of glitter.
const GEM: &[Mark] = &[
    Mark::Glyph { text: "\u{1F48E}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.04, ink: Ink::Second },
];

/// A rainbow with a bright ring behind it.
const RAINBOW: &[Mark] = &[
    Mark::Glyph { text: "\u{1F308}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.1), r: 0.95, width: 0.03, ink: Ink::Second },
];

/// A musical note.
const NOTE: &[Mark] = &[Mark::Glyph { text: "\u{1F3B5}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// A keyhole, a round eye over a tapering slot, a padlock at its foot.
const KEYHOLE: &[Mark] = &[
    Mark::Oval { at: (0.0, -0.5), r: (0.55, 0.55), turn: 0.0, ink: Ink::Light },
    Mark::Shape { pts: &[(-0.3, -0.2), (0.3, -0.2), (0.5, 0.8), (-0.5, 0.8)], ink: Ink::Light },
    Mark::Glyph { text: "\u{1F512}", at: (0.0, 1.15), size: 0.5, turn: 0.0, ink: Ink::Main },
];

/// A birthday cake.
const CAKE: &[Mark] = &[Mark::Glyph { text: "\u{1F382}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// A cassette's two reels with their spokes and the tape between them, a cassette above.
const TAPE: &[Mark] = &[
    Mark::Ring { at: (-0.55, 0.0), r: 0.42, width: 0.06, ink: Ink::Main },
    Mark::Ring { at: (0.55, 0.0), r: 0.42, width: 0.06, ink: Ink::Main },
    Mark::Ring { at: (-0.55, 0.0), r: 0.14, width: 0.05, ink: Ink::Second },
    Mark::Ring { at: (0.55, 0.0), r: 0.14, width: 0.05, ink: Ink::Second },
    Mark::Line { pts: &[(-0.55, 0.42), (0.55, 0.42)], width: 0.04, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F4FC}", at: (0.0, -0.9), size: 0.6, turn: 0.0, ink: Ink::Main },
];
