//! Songs of Sir's Focus playlist drawn by the scene kit, group C (`party_scenes`).

use super::*;

/// Hardly there before the chorus, full in it and in the break.
const LATE: Level = Level { intro: 0.2, verse: 0.1, build: 0.5, chorus: 0.9, solo: 1.0, outro: 0.2 };
/// Strongest where nothing is sung: the intro, the break and the end.
const BARE: Level = Level { intro: 1.0, verse: 0.35, build: 0.4, chorus: 0.3, solo: 1.0, outro: 1.0 };
/// Fully there in every part of the song.
const ALWAYS: Level = Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9 };

pub(super) const SONGS: [Song; 6] = [
    // Blitzkrieg Bop (Ramones): a photocopied punk flyer. Grey xerox stripes slant behind a
    // halftone of dots, a crowd's silhouette fills the foot, standing still, and a sneaker is stuck
    // to the paper in the corner, its toe lit.
    song(
        "blitzkriegbop",
        "ramones",
        look(0xFFFFFF, 0xCACAC4, 0xCACAC4, 0xCB746C, 0xFFFFFF, 0x7A120C, [0xFFFFFF, 0xE8261C, 0x8C8C88], 0x050505, Air::Grain, Type::Narrow),
        &[style(Kind::Slant)],
        &[style(Kind::Poster)],
        Stage::Whole,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x2A2A2A, 0x0A0A0A], level: STEADY },
            Layer { paint: Paint::Stripes { n: 10, angle: 0.35, speed: 0.01 }, colours: [0x6A6A66, 0x111111], level: Level { intro: 0.5, verse: 0.3, build: 0.5, chorus: 0.7, solo: 0.6, outro: 0.3 } },
            Layer { paint: Paint::Dots { size: 0.05 }, colours: [0xFFFFFF, 0x888888], level: STEADY },
            Layer { paint: Paint::Crowd { n: 18, height: 0.2 }, colours: [0x0A0A0A, 0x2A2A2A], level: STEADY },
            Layer { paint: Paint::Motif { art: SNEAKER, at: (0.9, -0.84), size: 0.1, n: 1, moves: Move::Still }, colours: [0xFFFFFF, 0xE8261C], level: ALWAYS },
        ],
    ),
    // Should I Stay or Should I Go (The Clash): a night split in two, the words on the left in its
    // cold half. A pool of teal light on the left, a pool of red heat on the right, a hairline
    // seam between them with a door ajar on it, a headlight beam leaning in from the red side.
    song(
        "shouldistayorshouldigo",
        "theclash",
        look(0xFF5442, 0xF4D8D0, 0x92CEC4, 0x14B8AA, 0x021412, 0x7A1E16, [0xFF5442, 0x14B8AA, 0xFFE9B0], 0x040608, Air::Edge, Type::Marker),
        &[style(Kind::Swing)],
        &[style(Kind::Echo)],
        Stage::Left,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x06161A, 0x0A2A2C], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.6, 0.0), r: 0.9 }, colours: [0x14B8AA, 0x0A2A2C], level: STEADY },
            Layer { paint: Paint::Light { at: (0.85, 0.1), r: 0.9 }, colours: [0xFF5442, 0x6A1810], level: STEADY },
            Layer { paint: Paint::Rules { n: 2, at: 0.3, gap: 0.03, across: false }, colours: [0xFFE9B0, 0x14B8AA], level: STEADY },
            Layer { paint: Paint::Beams { n: 2, from: Edge::Right, spread: 0.5, sweep: 0.04 }, colours: [0xFF5442, 0xFFE9B0], level: LATE },
            Layer { paint: Paint::Fog { n: 3, y: 0.7, size: 0.35, speed: 0.03 }, colours: [0x14B8AA, 0x0F3A3C], level: BARE },
            Layer { paint: Paint::Motif { art: DOOR, at: (0.3, 0.1), size: 0.3, n: 1, moves: Move::Sway }, colours: [0xFFE9B0, 0xFF5442], level: ALWAYS },
        ],
    ),
    // The Kids Aren't Alright (The Offspring): a saturated punk poster. Broad hot-pink stripes lean
    // across it under a halftone of dots, one lamp's yellow glow on the left, the words on the
    // right, and a skateboard standing alone.
    song(
        "thekidsarentalright",
        "offspring",
        look(0xFFE600, 0xFFC8E4, 0xE59CC4, 0xE0187A, 0xFFFFFF, 0x7A0A44, [0xFFE600, 0xE0187A, 0x2EC4FF], 0x12040C, Air::Haze, Type::Bold),
        &[style(Kind::Recoil)],
        &[style(Kind::Prism)],
        Stage::Right,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.95 }, colours: [0x8A0A50, 0x12040C], level: STEADY },
            Layer { paint: Paint::Stripes { n: 6, angle: -0.5, speed: 0.01 }, colours: [0xFF2D95, 0x5A0A3A], level: Level { intro: 1.2, verse: 1.2, build: 1.3, chorus: 1.4, solo: 1.3, outro: 1.0 } },
            Layer { paint: Paint::Dots { size: 0.07 }, colours: [0xFFE600, 0xFF2D95], level: Level { intro: 0.6, verse: 0.6, build: 0.7, chorus: 0.9, solo: 0.8, outro: 0.5 } },
            Layer { paint: Paint::Light { at: (-0.6, 0.1), r: 0.55 }, colours: [0xFFE600, 0x7A0A44], level: STEADY },
            Layer { paint: Paint::Motif { art: BOARD, at: (-0.58, 0.35), size: 0.22, n: 1, moves: Move::Still }, colours: [0xFFFFFF, 0x2EC4FF], level: ALWAYS },
        ],
    ),
    // Feel It Still (Portugal. The Man): a seventies record sleeve. Thick stripes bend in one curve
    // from the lower left corner across the dark, rust into teal, the hairlines of a retro sign
    // run below, a halftone drifts, and a pair of sunglasses hangs in the corner.
    song(
        "feelitstill",
        "portugaltheman",
        look(0xFFC83D, 0xF2E6C8, 0x91CDB8, 0xE8501C, 0xFFF2D6, 0x7A2E0C, [0xE8501C, 0xFFC83D, 0x1FA39A], 0x0A0604, Air::Haze, Type::Retro),
        &[style(Kind::Flex)],
        &[style(Kind::Prism)],
        Stage::Whole,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x2A1030, 0x0E0610], level: STEADY },
            Layer { paint: Paint::Wedge { n: 6, at: (-1.0, 1.0) }, colours: [0xB8481A, 0x178A82], level: STEADY },
            Layer { paint: Paint::Rules { n: 5, at: 0.8, gap: 0.04, across: true }, colours: [0xE8501C, 0x1FA39A], level: STEADY },
            Layer { paint: Paint::Dots { size: 0.08 }, colours: [0xFFC83D, 0xE8501C], level: LATE },
            Layer { paint: Paint::Motif { art: SHADES, at: (0.7, -0.62), size: 0.17, n: 1, moves: Move::Still }, colours: [0xFFC83D, 0xFFF2D6], level: ALWAYS },
        ],
    ),
    // GOSSIP (Maneskin, Tom Morello): a stage under a light truss, the words high on it. Lamps
    // hang from the truss and throw still beams in gold and white, a pool of red light on the
    // boards, a few specks of gold glitter rise, and a pair of lips stands on the stage.
    song(
        "gossip",
        "maneskin",
        look(0xFF3D5A, 0xF4C6CE, 0xC78894, 0xD4A537, 0x1A0008, 0x6E0A1E, [0xFF2D55, 0xFFD36B, 0xFFFFFF], 0x120206, Air::Grain, Type::Wide),
        &[style(Kind::Ticker)],
        &[style(Kind::Echo)],
        Stage::Whole,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x3A0010, 0x1A0408], level: STEADY },
            Layer { paint: Paint::Truss { lamps: 6 }, colours: [0xFFD36B, 0xFFFFFF], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, 0.8), r: 0.6 }, colours: [0xFF2D55, 0x3A0010], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 10, size: 0.014, speed: -0.05, sway: 0.4 }, colours: [0xD4A537, 0xFFE9A8], level: LATE },
            Layer { paint: Paint::Motif { art: MOUTH, at: (0.0, 0.7), size: 0.14, n: 1, moves: Move::Still }, colours: [0xFF2D55, 0xFFD36B], level: ALWAYS },
        ],
    ),
    // Feed the Machine (Poor Man's Poison): an industrial hall, the words on the right. A furnace
    // glow behind a factory floor in perspective, a belt's hairlines along it, steam rising and
    // a few embers, and a great brass gear turning slowly on the left.
    song(
        "feedthemachine",
        "poormanspoison",
        look(0xFFB03B, 0xE8D3A8, 0xB99F71, 0xB79064, 0x4A2408, 0x4A2408, [0xFF7A18, 0xC8873A, 0x3FA7A0], 0x0C0704, Air::Grain, Type::Sign),
        &[style(Kind::Blocks)],
        &[style(Kind::Stomp)],
        Stage::Right,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.85 }, colours: [0x1A0C04, 0x7A3A10], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.5, 0.1), r: 0.7 }, colours: [0xFF7A18, 0x4A2408], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.55, speed: 0.03, cells: 10 }, colours: [0xC8873A, 0x3A2410], level: BARE },
            Layer { paint: Paint::Fog { n: 6, y: 0.3, size: 0.3, speed: 0.04 }, colours: [0xC8873A, 0x3A2410], level: BARE },
            Layer { paint: Paint::Fall { shape: Shape::Ember, n: 10, size: 0.011, speed: -0.1, sway: 0.3 }, colours: [0xFF7A18, 0xFFD39A], level: LATE },
            Layer { paint: Paint::Rules { n: 3, at: 0.7, gap: 0.05, across: true }, colours: [0xC8873A, 0x3FA7A0], level: STEADY },
            Layer { paint: Paint::Motif { art: GEAR, at: (-0.55, -0.05), size: 0.4, n: 1, moves: Move::Spin }, colours: [0xB79064, 0x3FA7A0], level: ALWAYS },
        ],
    ),
];

/// A sneaker, with a spark of light at its toe.
const SNEAKER: &[Mark] = &[
    Mark::Glyph { text: "\u{1F45F}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.7, 0.3), r: 0.1, width: 0.05, ink: Ink::Second },
];

/// A door, with a bar of light under it.
const DOOR: &[Mark] = &[
    Mark::Glyph { text: "\u{1F6AA}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Line { pts: &[(-0.7, 0.98), (0.7, 0.98)], width: 0.06, ink: Ink::Second },
];

/// A skateboard.
const BOARD: &[Mark] = &[Mark::Glyph { text: "\u{1F6F9}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// Sunglasses, with a glint on a lens.
const SHADES: &[Mark] = &[
    Mark::Glyph { text: "\u{1F576}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Line { pts: &[(-0.6, -0.2), (-0.4, -0.05)], width: 0.05, ink: Ink::Second },
];

/// A mouth.
const MOUTH: &[Mark] = &[Mark::Glyph { text: "\u{1F444}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// A gear, with a ring of light about it.
const GEAR: &[Mark] = &[
    Mark::Glyph { text: "\u{2699}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 1.1, width: 0.04, ink: Ink::Second },
];
