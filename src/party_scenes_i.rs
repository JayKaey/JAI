//! Songs of Sir's Focus playlist drawn by the scene kit, group I (`party_scenes`).

use super::*;

/// Faint behind the verses, fuller in the chorus and the breaks.
const QUIET: Level = Level { intro: 0.6, verse: 0.3, build: 0.5, chorus: 0.7, solo: 0.9, outro: 0.4 };
/// The emblem's own: it holds the eye in the intro and the breaks and keeps its place under words.
const EMBLEM: Level = Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8 };

pub(super) const SONGS: [Song; 6] = [
    // Chabos wissen, wer der Babo ist, swing version (Marti Fischer): a 1930s swing club on a
    // cinema screen. One warm spotlight falls on the stage floor behind the words, a haze of smoke
    // hangs in its cone, a few specks of dust drift and the saxophone stands in the picture's top.
    song(
        "chaboswissenwerderbaboist",
        "martifischer",
        look(0xFFE3A3, 0xF5E6C8, 0xB2A891, 0x8EB69F, 0x062E2A, 0x062E2A, [0xFF9F1C, 0xFFF1D6, 0x12806F], 0x050807, Air::Grain, Type::Retro),
        &[style(Kind::Echo)],
        &[style(Kind::Flex)],
        Stage::Cinema,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x1C1306, 0x5A3A0A], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, 0.55), r: 0.7 }, colours: [0xFFC83D, 0x5A3A0A], level: STEADY },
            Layer { paint: Paint::Beams { n: 1, from: Edge::Top, spread: 0.6, sweep: 0.03 }, colours: [0xFFF1B0, 0xFFC83D], level: Level { intro: 0.7, verse: 0.3, build: 0.6, chorus: 0.9, solo: 1.0, outro: 0.4 } },
            Layer { paint: Paint::Fog { n: 5, y: 0.5, size: 0.3, speed: 0.03 }, colours: [0x8A6A3A, 0xFFE08A], level: QUIET },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 14, size: 0.03, speed: 0.06, sway: 0.7 }, colours: [0xFFE08A, 0xC9822B], level: QUIET },
            Layer { paint: Paint::Letterbox, colours: [0xFFC83D, 0x050807], level: STEADY },
            Layer { paint: Paint::Motif { art: SAX, at: (0.6, 0.0), size: 0.24, n: 1, moves: Move::Float }, colours: [0xFFC83D, 0xFFF1B0], level: EMBLEM },
        ],
    ),
    // Houdini (Eminem): a magician's stage. One spotlight cuts through purple smoke onto a pool of
    // light on the floor, the hat stands at the lower left, and the smoke thickens in the chorus
    // until the stage is hard to see.
    song(
        "houdini",
        "eminem",
        look(0xFFD36E, 0xE6D8FF, 0xB194E4, 0xAE8CE3, 0x3A1670, 0x3A1670, [0x9B5CFF, 0xFFD36E, 0xFF5CC8], 0x07040E, Air::Haze, Type::Bold),
        &[style(Kind::Stardust)],
        &[style(Kind::Stardust)],
        Stage::Whole,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.55 }, colours: [0x1A0838, 0x4A1A8A], level: STEADY },
            Layer { paint: Paint::Beams { n: 1, from: Edge::Top, spread: 0.5, sweep: 0.03 }, colours: [0xFFF1C8, 0xFFD36E], level: Level { intro: 0.8, verse: 0.5, build: 0.7, chorus: 1.0, solo: 1.0, outro: 0.6 } },
            Layer { paint: Paint::Light { at: (0.0, 0.8), r: 0.6 }, colours: [0xFFD36E, 0x3A1A78], level: STEADY },
            Layer { paint: Paint::Fog { n: 8, y: 0.65, size: 0.35, speed: 0.05 }, colours: [0x7B3FD1, 0xC9A6FF], level: Level { intro: 0.6, verse: 0.4, build: 0.6, chorus: 1.0, solo: 0.9, outro: 0.5 } },
            Layer { paint: Paint::Motif { art: HAT, at: (-0.75, 0.6), size: 0.24, n: 1, moves: Move::Still }, colours: [0xFFD36E, 0x9B5CFF], level: EMBLEM },
        ],
    ),
    // Fun, Fun, Fun (Pharrell Williams): a cartoon fun-park poster, the words in a column at the
    // left. A blue and yellow print of dots under slow stripes, a loose bunch of bananas at the
    // right and confetti drifting down.
    song(
        "funfunfun",
        "pharrellwilliams",
        look(0xFFE600, 0xDDF0FF, 0x86B6F4, 0x87B6F1, 0x0A2A6A, 0x0A2A6A, [0xFFE600, 0x2E9BFF, 0xFF6A3D], 0x050A14, Air::Clear, Type::Marker),
        &[style(Kind::Constellation)],
        &[style(Kind::Flex)],
        Stage::Left,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x0A2A6A, 0x1E6FE0], level: Level { intro: 0.8, verse: 0.5, build: 0.6, chorus: 0.8, solo: 1.0, outro: 0.8 } },
            Layer { paint: Paint::Stripes { n: 7, angle: 0.35, speed: 0.03 }, colours: [0xFFE600, 0x2E9BFF], level: Level { intro: 0.7, verse: 0.3, build: 0.5, chorus: 0.7, solo: 1.0, outro: 0.7 } },
            Layer { paint: Paint::Dots { size: 0.06 }, colours: [0x2E9BFF, 0xFFE600], level: Level { intro: 0.5, verse: 0.2, build: 0.4, chorus: 0.4, solo: 0.8, outro: 0.4 } },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 24, size: 0.022, speed: 0.1, sway: 0.7 }, colours: [0xFFE600, 0xFF6A3D], level: STEADY },
            Layer { paint: Paint::Motif { art: BANANA, at: (0.68, 0.2), size: 0.2, n: 3, moves: Move::Sway }, colours: [0xFFE600, 0xFF6A3D], level: EMBLEM },
        ],
    ),
    // Survivor / I Will Survive (Glee Cast): a show-choir hall in rose and steel, the words as a
    // subtitle at the foot. A row of tall arched windows glows behind a rig of lamps whose beams
    // stand still, a warm pool of light holds the microphone at the left.
    song(
        "survivoriwillsurvive",
        "gleecast",
        look(0xFFEDE6, 0xC4C8D8, 0xE0A0A8, 0xC47A88, 0xFFFFFF, 0x5A2030, [0xE87A8A, 0xE6E6FF, 0xFFB0A0], 0x0A0608, Air::Edge, Type::Wide),
        &[style(Kind::Spiral)],
        &[style(Kind::Echo)],
        Stage::Low,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.55 }, colours: [0x2A1018, 0x7A3A4A], level: STEADY },
            Layer { paint: Paint::Arches { n: 5, height: 0.8 }, colours: [0xE6B0B8, 0x5A6478], level: QUIET },
            Layer { paint: Paint::Truss { lamps: 5 }, colours: [0xFFE6E0, 0xE87A8A], level: Level { intro: 0.6, verse: 0.4, build: 0.7, chorus: 1.0, solo: 1.0, outro: 0.4 } },
            Layer { paint: Paint::Light { at: (-0.6, -0.3), r: 0.5 }, colours: [0xFFD0C8, 0x5A2030], level: STEADY },
            Layer { paint: Paint::Motif { art: MIC, at: (-0.6, -0.3), size: 0.3, n: 1, moves: Move::Sway }, colours: [0xFFEDE6, 0xE87A8A], level: EMBLEM },
        ],
    ),
    // Carnival (John Michael Howell): a night fair, the words as a headline over its midway. A tent
    // stands at the lower left under a sky of stars, sparks of sparklers fall, a wheel of orange
    // rays turns slowly at the right, and a marquee of bulbs runs round the screen.
    song(
        "carnival",
        "johnmichaelhowell",
        look(0xFFF1D6, 0xE8C8A8, 0xE4776C, 0xE47F72, 0x7A0F18, 0x7A0F18, [0xE0262F, 0xFFF1D6, 0xFFB03D], 0x0C0505, Air::Haze, Type::Sign),
        &[style(Kind::Recoil)],
        &[style(Kind::Flex)],
        Stage::High,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.85 }, colours: [0x1A0608, 0x5A1018], level: STEADY },
            Layer { paint: Paint::Stars { n: 70, drift: 0.003 }, colours: [0xFFF1D6, 0xFFB03D], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.66, 0.5), n: 12, turn: 0.08 }, colours: [0xFFB03D, 0xFFF1D6], level: Level { intro: 0.9, verse: 0.4, build: 0.5, chorus: 0.6, solo: 1.0, outro: 0.6 } },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 16, size: 0.02, speed: 0.07, sway: 0.7 }, colours: [0xFFB03D, 0xFFF1D6], level: STEADY },
            Layer { paint: Paint::Frame { rim: Rim::Bulbs, inset: 0.035 }, colours: [0xFFF1D6, 0xE0262F], level: Level { intro: 1.0, verse: 0.8, build: 1.0, chorus: 1.2, solo: 1.0, outro: 0.8 } },
            Layer { paint: Paint::Motif { art: TENT, at: (-0.6, 0.5), size: 0.26, n: 1, moves: Move::Still }, colours: [0xE0262F, 0xFFF1D6], level: EMBLEM },
        ],
    ),
    // The Bidding (Tally Hall): an old auction house, the words at the right. At the left one gold
    // lamp hangs over the gavel in a soft pool of light, paper dust drifts in the lamp's cone; the
    // lamp warms in the chorus.
    song(
        "thebidding",
        "tallyhall",
        look(0xF2C14E, 0xD9C3A0, 0xA2A97F, 0x859470, 0x0F2E1C, 0x0F2E1C, [0xFFB347, 0x1F6B45, 0x8A3B1E], 0x060805, Air::Haze, Type::Serif),
        &[style(Kind::Stardust)],
        &[style(Kind::Recoil)],
        Stage::Right,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x0A1A10, 0x1F5A36], level: STEADY },
            Layer { paint: Paint::Dots { size: 0.07 }, colours: [0xB08A5A, 0x2F7A4A], level: Level { intro: 0.5, verse: 0.2, build: 0.3, chorus: 0.3, solo: 0.6, outro: 0.3 } },
            Layer { paint: Paint::Beams { n: 1, from: Edge::Top, spread: 0.45, sweep: 0.0 }, colours: [0xF2C14E, 0xB08A5A], level: Level { intro: 0.8, verse: 0.5, build: 0.7, chorus: 1.2, solo: 1.0, outro: 0.5 } },
            Layer { paint: Paint::Light { at: (-0.55, 0.45), r: 0.45 }, colours: [0xF2C14E, 0x5A3A0A], level: STEADY },
            Layer { paint: Paint::Fog { n: 5, y: 0.2, size: 0.3, speed: 0.025 }, colours: [0x8A6A3A, 0xD9C3A0], level: Level { intro: 0.9, verse: 0.7, build: 0.7, chorus: 0.5, solo: 1.0, outro: 0.6 } },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 10, size: 0.025, speed: 0.04, sway: 0.6 }, colours: [0xF2C14E, 0xB08A5A], level: QUIET },
            Layer { paint: Paint::Motif { art: GAVEL, at: (-0.55, 0.3), size: 0.3, n: 1, moves: Move::Float }, colours: [0xF2C14E, 0xF6E8C8], level: EMBLEM },
        ],
    ),
];

/// A saxophone, in a spotlit ring.
const SAX: &[Mark] = &[
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.04, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F3B7}", at: (0.0, 0.0), size: 1.8, turn: 0.0, ink: Ink::Main },
];

/// A top hat with a gold ring of light about it and a spark above.
const HAT: &[Mark] = &[
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.04, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F3A9}", at: (0.0, 0.0), size: 1.8, turn: 0.0, ink: Ink::Main },
    Mark::Oval { at: (0.7, -0.75), r: (0.08, 0.08), turn: 0.0, ink: Ink::Light },
];

/// A banana.
const BANANA: &[Mark] = &[Mark::Glyph { text: "\u{1F34C}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// A microphone under a halo.
const MIC: &[Mark] = &[
    Mark::Ring { at: (0.0, -0.1), r: 0.9, width: 0.04, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F3A4}", at: (0.0, 0.0), size: 1.8, turn: 0.0, ink: Ink::Main },
];

/// A circus tent.
const TENT: &[Mark] = &[
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.04, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F3AA}", at: (0.0, 0.0), size: 1.8, turn: 0.0, ink: Ink::Main },
];

/// A gavel.
const GAVEL: &[Mark] = &[Mark::Glyph { text: "\u{1F528}", at: (0.0, 0.0), size: 1.8, turn: 0.0, ink: Ink::Main }];
