//! Songs of Sir's Focus playlist drawn by the scene kit, group D (`party_scenes`).

use super::*;

/// Hardly there before the chorus, full in it and in the break.
const LATE: Level = Level { intro: 0.2, verse: 0.1, build: 0.5, chorus: 0.9, solo: 1.0, outro: 0.2 };
/// Strongest where nothing is sung: the intro, the break and the end.
const BARE: Level = Level { intro: 1.0, verse: 0.35, build: 0.4, chorus: 0.3, solo: 1.0, outro: 1.0 };
/// Fully there in every part of the song.
const ALWAYS: Level = Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9 };

pub(super) const SONGS: [Song; 5] = [
    // Lying from You (Linkin Park): a shattered mirror in the dark. A few shards of glass sink
    // slowly through cold blue light, a red light leans in from the top in the chorus, mist lies
    // low, and a pair of theatre masks hangs in the corner.
    song(
        "lyingfromyou",
        "linkinpark",
        look(0x8EC5FF, 0xA7B4C4, 0x7F8EA2, 0xB9707F, 0xFFF1F1, 0x5E0C14, [0xD01C2A, 0x3C7BC4, 0xB5DBFF], 0x04070C, Air::Grain, Type::Narrow),
        &[style(Kind::Echo)],
        &[style(Kind::Flex)],
        Stage::Whole,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x0A1830, 0x1B3A5C], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, 0.1), r: 0.9 }, colours: [0x3C7BC4, 0x0A1830], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Shard, n: 10, size: 0.026, speed: 0.04, sway: 0.2 }, colours: [0xB5DBFF, 0x3C7BC4], level: STEADY },
            Layer { paint: Paint::Beams { n: 2, from: Edge::Top, spread: 0.4, sweep: 0.03 }, colours: [0xD01C2A, 0x5E0C14], level: LATE },
            Layer { paint: Paint::Fog { n: 4, y: 0.75, size: 0.4, speed: 0.03 }, colours: [0x3C7BC4, 0x0A1830], level: BARE },
            Layer { paint: Paint::Motif { art: MASKS, at: (0.7, -0.55), size: 0.14, n: 1, moves: Move::Still }, colours: [0xB5DBFF, 0xD01C2A], level: ALWAYS },
            Layer { paint: Paint::Vignette { reach: 0.35 }, colours: [0x0A1830, 0x000000], level: STEADY },
        ],
    ),
    // Figure.09 (Linkin Park): a cold green computer screen, the words low like a console's line.
    // Scan lines roll slowly down it over a flat grid in perspective, a few pixels of code sink
    // through, and a robot's face glows in the corner.
    song(
        "figure09",
        "linkinpark",
        look(0x4DFF9C, 0xC2EBD6, 0x9FCFB5, 0x0F8F54, 0x02140B, 0x0A4A2A, [0x4DFF9C, 0x0F8F54, 0xB8FFD8], 0x020A06, Air::Clear, Type::Narrow),
        &[style(Kind::Script), style(Kind::Glide)],
        &[style(Kind::Glide)],
        Stage::Low,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x021008, 0x0A3A20], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.3, speed: 0.04, cells: 14 }, colours: [0x0F8F54, 0x4DFF9C], level: BARE },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 24, size: 0.009, speed: 0.1, sway: 0.0 }, colours: [0x4DFF9C, 0x0F8F54], level: LATE },
            Layer { paint: Paint::Scan { gap: 0.012 }, colours: [0x4DFF9C, 0x0F8F54], level: ALWAYS },
            Layer { paint: Paint::Motif { art: ROBOT, at: (0.7, -0.5), size: 0.18, n: 1, moves: Move::Still }, colours: [0x4DFF9C, 0x0F8F54], level: ALWAYS },
        ],
    ),
    // Toxicity (System Of A Down): a poisoned yard at night, the words in the hazard sky above its
    // fence. Hazard stripes lean across a sickly sky, acid mist rolls, spores sink slowly, a chain-link
    // fence stands across the foot, and a radiation sign turns below the words.
    song(
        "toxicity",
        "systemofadown",
        look(0xB6FF3C, 0xC9D6A0, 0x98A375, 0x5A8A12, 0x0A1004, 0x2E4A06, [0xB6FF3C, 0x5A8A12, 0xE8FF9A], 0x050802, Air::Haze, Type::Heavy),
        &[style(Kind::Hinge)],
        &[style(Kind::Stardust)],
        Stage::High,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.65 }, colours: [0x0E1A06, 0x5A8A12], level: STEADY },
            Layer { paint: Paint::Stripes { n: 6, angle: 0.8, speed: 0.01 }, colours: [0x8AB82A, 0x0A1004], level: Level { intro: 0.4, verse: 0.25, build: 0.35, chorus: 0.4, solo: 0.5, outro: 0.3 } },
            Layer { paint: Paint::Fog { n: 8, y: 0.5, size: 0.45, speed: 0.05 }, colours: [0x5A8A12, 0x1A2A06], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 12, size: 0.012, speed: 0.03, sway: 0.5 }, colours: [0xC9D6A0, 0x5A8A12], level: BARE },
            Layer { paint: Paint::Fence { top: 0.4, cell: 0.07 }, colours: [0xC8E86A, 0x050802], level: STEADY },
            Layer { paint: Paint::Motif { art: RADIATION, at: (0.0, 0.72), size: 0.16, n: 1, moves: Move::Spin }, colours: [0xB6FF3C, 0x5A8A12], level: ALWAYS },
        ],
    ),
    // For Whom The Bell Tolls (Metallica): the one grey scene, one huge word at a time in its middle.
    // A belfry's tall dark windows stand behind in smoke, a slow shaft of cold light falls down
    // the middle, and a bell hangs small in the corner.
    song(
        "forwhomthebelltolls",
        "metallica",
        look(0xE6E0D8, 0xC4BFB8, 0xC4BFB8, 0x9C6662, 0xF2EEE8, 0x3A0A0A, [0x6A7078, 0x8A9098, 0xB4B8BE], 0x070707, Air::Grain, Type::Heavy),
        &[style(Kind::Swing)],
        &[style(Kind::Poster)],
        Stage::Whole,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x14141A, 0x4A4A54], level: STEADY },
            Layer { paint: Paint::Arches { n: 3, height: 0.9 }, colours: [0x6A7078, 0x1A1A1E], level: Level { intro: 0.6, verse: 0.35, build: 0.4, chorus: 0.4, solo: 0.7, outro: 0.5 } },
            Layer { paint: Paint::Fog { n: 6, y: 0.55, size: 0.5, speed: 0.03 }, colours: [0x6A7078, 0x2A2A2E], level: STEADY },
            Layer { paint: Paint::Beams { n: 1, from: Edge::Top, spread: 0.12, sweep: 0.02 }, colours: [0xE6E0D8, 0x8A9098], level: STEADY },
            Layer { paint: Paint::Motif { art: BELL, at: (0.0, -0.82), size: 0.07, n: 1, moves: Move::Sway }, colours: [0xE6E0D8, 0x8E1B1B], level: ALWAYS },
            Layer { paint: Paint::Vignette { reach: 0.4 }, colours: [0x070707, 0x000000], level: STEADY },
        ],
    ),
    // Can You Feel My Heart (Bring Me The Horizon): a cold dark void, the words on the left on a
    // heartbeat's line. An anatomical heart hangs on the right in a slow pool of red light, a
    // monitor's trace waves under the words, and drops sink slowly through ice-blue light.
    song(
        "canyoufeelmyheart",
        "bringmethehorizon",
        look(0xFF4A5E, 0xBCD4EA, 0xA9C0D6, 0xC07E94, 0x5E0A18, 0x5E0A18, [0xC4152A, 0x2F8FD8, 0xBFE6FF], 0x03060C, Air::Clear, Type::Wide),
        &[style(Kind::Glide)],
        &[style(Kind::Echo)],
        Stage::Left,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x03060C, 0x0A1A30], level: STEADY },
            Layer { paint: Paint::Light { at: (0.58, -0.3), r: 0.7 }, colours: [0xC4152A, 0x2F8FD8], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Drop, n: 10, size: 0.02, speed: 0.08, sway: 0.1 }, colours: [0xBFE6FF, 0x2F8FD8], level: STEADY },
            Layer { paint: Paint::Ribbons { n: 1, y: 0.62, waves: 4.0, speed: 0.08 }, colours: [0xFF4A5E, 0xC4152A], level: ALWAYS },
            Layer { paint: Paint::Motif { art: HEART, at: (0.62, -0.3), size: 0.4, n: 1, moves: Move::Still }, colours: [0xFF4A5E, 0xC4152A], level: ALWAYS },
            Layer { paint: Paint::Vignette { reach: 0.4 }, colours: [0x03060C, 0x000000], level: STEADY },
        ],
    ),
];

/// Two theatre masks with a crack of light across them.
const MASKS: &[Mark] = &[
    Mark::Glyph { text: "\u{1F3AD}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Line { pts: &[(-0.2, -0.9), (0.05, -0.2), (-0.1, 0.3), (0.2, 0.9)], width: 0.03, ink: Ink::Second },
];

/// A robot's face behind a ring of signal.
const ROBOT: &[Mark] = &[
    Mark::Glyph { text: "\u{1F916}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 1.15, width: 0.03, ink: Ink::Second },
];

/// The radiation sign inside a warning ring.
const RADIATION: &[Mark] = &[
    Mark::Glyph { text: "\u{2622}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 1.1, width: 0.05, ink: Ink::Second },
];

/// A bell with a light at its foot.
const BELL: &[Mark] = &[
    Mark::Glyph { text: "\u{1F514}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Oval { at: (0.0, 1.0), r: (0.3, 0.12), turn: 0.0, ink: Ink::Second },
];

/// An anatomical heart.
const HEART: &[Mark] = &[Mark::Glyph { text: "\u{1FAC0}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];
