//! Songs of Sir's Focus playlist drawn by the scene kit, group H (`party_scenes`).

use super::*;

/// The emblem's own: it holds the eye in the intro and the breaks and keeps its place under words.
const EMBLEM: Level = Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8 };
/// Faint behind the verses, fuller in the chorus and the breaks.
const SOFT: Level = Level { intro: 0.6, verse: 0.3, build: 0.5, chorus: 0.8, solo: 0.9, outro: 0.4 };

pub(super) const SONGS: [Song; 6] = [
    // Bombs Away (Shotgun Willy): a night air raid on a cinema screen. Searchlights climb from
    // below through slow smoke into a blood-red sky, a few coals rise, the bomber XX
    song(
        "bombsaway",
        "shotgunwilly",
        look(0xFF4A3C, 0xFFD2C4, 0xBE877D, 0xED8180, 0x5E0C14, 0x5E0C14, [0xFF3B30, 0xFFC93C, 0x8A1020], 0x0A0304, Air::Grain, Type::Marker),
        &[style(Kind::Blocks)],
        &[style(Kind::Recoil)],
        Stage::Cinema,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x3A0A10, 0xC4202A], level: STEADY },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Bottom, spread: 0.9, sweep: 0.05 }, colours: [0xFFE9B0, 0xFFC93C], level: Level { intro: 0.9, verse: 0.8, build: 1.0, chorus: 1.3, solo: 1.3, outro: 0.8 } },
            Layer { paint: Paint::Fog { n: 6, y: 0.6, size: 0.32, speed: 0.04 }, colours: [0x6A1A1E, 0xFF7A4A], level: Level { intro: 0.5, verse: 0.4, build: 0.6, chorus: 0.8, solo: 0.9, outro: 0.5 } },
            Layer { paint: Paint::Fall { shape: Shape::Ember, n: 10, size: 0.02, speed: -0.1, sway: 0.5 }, colours: [0xFFC93C, 0xFF3B30], level: SOFT },
            Layer { paint: Paint::Letterbox, colours: [0xFFC93C, 0x0A0304], level: STEADY },
            Layer { paint: Paint::Motif { art: BOMB, at: (0.62, -0.3), size: 0.22, n: 1, moves: Move::Still }, colours: [0xF4E4D6, 0xFFC93C], level: EMBLEM },
        ],
    ),
    // Married to the Bag (Shotgun Willy): a bank in green and gold, the words at the right. The
    // money bag floats at the left in a soft pool of gold light over a faint ledger grid, and coins
    // fall slowly through the green; the chorus pours more.
    song(
        "marriedtothebag",
        "shotgunwilly",
        look(0xFFD84A, 0xCFEFC0, 0x8EB588, 0x7FBA85, 0x0F3D1E, 0x0F3D1E, [0x2ECC71, 0xFFD84A, 0x0E5A2A], 0x020A05, Air::Haze, Type::Wide),
        &[style(Kind::Prism)],
        &[style(Kind::Prism)],
        Stage::Right,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x0B4A22, 0x1C8C46], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.45, speed: 0.04, cells: 12 }, colours: [0x2ECC71, 0x0E5A2A], level: SOFT },
            Layer { paint: Paint::Light { at: (-0.55, 0.05), r: 0.5 }, colours: [0xFFD84A, 0x0F5A2A], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 22, size: 0.035, speed: 0.12, sway: 0.4 }, colours: [0xFFD84A, 0xC99A1E], level: Level { intro: 0.4, verse: 0.4, build: 0.7, chorus: 1.2, solo: 1.0, outro: 0.4 } },
            Layer { paint: Paint::Motif { art: BAG, at: (-0.55, 0.05), size: 0.32, n: 1, moves: Move::Float }, colours: [0xFFD84A, 0x2ECC71], level: EMBLEM },
        ],
    ),
    // Warteliste (Waifu Jackson): a waiting room, the words at the right of a great wall clock. A
    // strip of fluorescent tubes hangs from the ceiling, fine scan lines hum, and the clock's ring
    // with its twelve ticks stands at the left.
    song(
        "warteliste",
        "waifujackson",
        look(0xB6F2C8, 0xE6F7EC, 0xA1C1AC, 0x8FD9A8, 0x0A1A10, 0x1E4A33, [0x9FE8B8, 0xE8FFF0, 0x5CBF8A], 0x040A07, Air::Edge, Type::Narrow),
        &[style(Kind::Glide)],
        &[style(Kind::Echo)],
        Stage::Right,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x1A3326, 0x0A1A10], level: STEADY },
            Layer { paint: Paint::Truss { lamps: 4 }, colours: [0xE8FFF0, 0x9FE8B8], level: SOFT },
            Layer { paint: Paint::Scan { gap: 0.012 }, colours: [0x9FE8B8, 0x1E4A33], level: STEADY },
            Layer { paint: Paint::Motif { art: CLOCK_FACE, at: (-0.6, -0.5), size: 0.3, n: 1, moves: Move::Still }, colours: [0xB6F2C8, 0xE8FFF0], level: EMBLEM },
        ],
    ),
    // Nutella Ficker (Waifu Jackson): a breakfast table seen from above, the words large and pale
    // at its foot. A warm cream sky with a pool of light, the jar with its spoon floats in it,
    // chocolate drips and hazelnuts fall slowly, and a fine print of dots lies over the cloth.
    song(
        "nutellaficker",
        "waifujackson",
        look(0xFFE2B8, 0xEBCFA8, 0xC9A47C, 0xA87D5B, 0xFFF1DC, 0x3A1D0C, [0xC8742F, 0xFFF1DC, 0x5A2A10], 0x070302, Air::Haze, Type::Retro),
        &[style(Kind::Poster)],
        &[style(Kind::Prism)],
        Stage::Low,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x5A3318, 0xD8944E], level: STEADY },
            Layer { paint: Paint::Dots { size: 0.06 }, colours: [0x8A5A2E, 0xC8894A], level: SOFT },
            Layer { paint: Paint::Light { at: (0.0, -0.35), r: 0.55 }, colours: [0xF0C27B, 0x8A5A2E], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Drop, n: 12, size: 0.05, speed: 0.1, sway: 0.0 }, colours: [0x6B3A1E, 0x3A1D0C], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 8, size: 0.04, speed: 0.1, sway: 0.4 }, colours: [0xC8894A, 0xFFE2B8], level: SOFT },
            Layer { paint: Paint::Motif { art: JAR, at: (0.0, -0.45), size: 0.28, n: 1, moves: Move::Float }, colours: [0xF0B070, 0xFFE2B8], level: EMBLEM },
        ],
    ),
    // Cool & Fresh (Julien Bam, Julia Beautx): the view from inside an ice-cold drink, the words in
    // a column at the left. Shafts of light fall through the water, thick columns of bubbles rise,
    // mint leaves float, a lemon shines at the upper right and ice cubes lie at its foot.
    song(
        "coolfresh",
        "julienbam",
        look(0x7DF3FF, 0xD7FBF0, 0x8BBCBB, 0x00B8D9, 0x02161C, 0x07566B, [0x00E5FF, 0xB6FFB0, 0xFFF04D], 0x02080B, Air::Clear, Type::Wide),
        &[style(Kind::Blocks)],
        &[style(Kind::Flex)],
        Stage::Left,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.85 }, colours: [0x0A6C86, 0x03222C], level: STEADY },
            Layer { paint: Paint::Surface { shafts: 7 }, colours: [0xBDF6FF, 0x00E5FF], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.7, -0.5), r: 0.18, bands: 0 }, colours: [0xFFF04D, 0xB6FFB0], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 60, size: 0.018, speed: -0.14, sway: 0.5 }, colours: [0x9FF7FF, 0x00E5FF], level: Level { intro: 0.8, verse: 0.8, build: 1.0, chorus: 1.4, solo: 1.0, outro: 0.6 } },
            Layer { paint: Paint::Fall { shape: Shape::Leaf, n: 6, size: 0.04, speed: 0.06, sway: 0.9 }, colours: [0xB6FFB0, 0x4CC38A], level: STEADY },
            Layer { paint: Paint::Motif { art: ICE, at: (0.66, 0.42), size: 0.15, n: 2, moves: Move::Sway }, colours: [0xBDF6FF, 0x00E5FF], level: EMBLEM },
        ],
    ),
    // Tut uns leid (Julien Bam): an apology written by hand on a sheet of ruled letter paper, the
    // words at the right in a brush hand. Fine rules run across the page in blush pink, a warm
    // light falls on it, petals drift slowly and the folded hands stand at the left.
    song(
        "tutunsleid",
        "julienbam",
        look(0xFFB3C7, 0xFFE0E8, 0xC59BA7, 0xE8799A, 0x1A0A10, 0x5C2A3C, [0xFF9EB8, 0xFFFFFF, 0xFFC2A8], 0x0B0508, Air::Haze, Type::Brush),
        &[style(Kind::FollowFocus)],
        &[style(Kind::Echo)],
        Stage::Right,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x5A1F36, 0xE0708F], level: STEADY },
            Layer { paint: Paint::Rules { n: 9, at: -0.65, gap: 0.17, across: true }, colours: [0xFFE0E8, 0xE8799A], level: SOFT },
            Layer { paint: Paint::Light { at: (0.2, -0.2), r: 0.7 }, colours: [0xFF9EB8, 0xE8799A], level: STEADY },
            Layer { paint: Paint::Fog { n: 3, y: 0.5, size: 0.3, speed: 0.03 }, colours: [0xFF9EB8, 0xE8799A], level: SOFT },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 20, size: 0.03, speed: 0.08, sway: 0.8 }, colours: [0xFFB3C7, 0xFFE0E8], level: STEADY },
            Layer { paint: Paint::Motif { art: HANDS, at: (-0.64, -0.1), size: 0.3, n: 1, moves: Move::Float }, colours: [0xFFE0E8, 0xFFFFFF], level: EMBLEM },
        ],
    ),
];

/// A falling bomb drawn plainly beside a bomber: the round body, its three fins and its fuse.
const BOMB: &[Mark] = &[
    Mark::Glyph { text: "\u{2708}", at: (-0.5, -0.1), size: 1.3, turn: 0.0, ink: Ink::Second },
    Mark::Oval { at: (0.65, 0.45), r: (0.3, 0.5), turn: 0.0, ink: Ink::Main },
    Mark::Shape { pts: &[(0.5, -0.1), (0.8, -0.1), (0.95, -0.7), (0.35, -0.7)], ink: Ink::Second },
    Mark::Line { pts: &[(0.65, -0.1), (0.65, -0.9)], width: 0.06, ink: Ink::Light },
];
/// A money bag with a ring of gold about it.
const BAG: &[Mark] = &[
    Mark::Glyph { text: "\u{1F4B0}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.04, ink: Ink::Second },
];
/// A wall clock: the ring of its rim, twelve ticks, the glyph of its face and hands.
const CLOCK_FACE: &[Mark] = &[
    Mark::Ring { at: (0.0, 0.0), r: 1.0, width: 0.05, ink: Ink::Main },
    Mark::Line { pts: &[(0.0, -0.9), (0.0, -0.75)], width: 0.04, ink: Ink::Second },
    Mark::Line { pts: &[(0.9, 0.0), (0.75, 0.0)], width: 0.04, ink: Ink::Second },
    Mark::Line { pts: &[(0.0, 0.9), (0.0, 0.75)], width: 0.04, ink: Ink::Second },
    Mark::Line { pts: &[(-0.9, 0.0), (-0.75, 0.0)], width: 0.04, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F55B}", at: (0.0, 0.0), size: 1.3, turn: 0.0, ink: Ink::Main },
];
/// A jar with a puddle of spread under it.
const JAR: &[Mark] = &[
    Mark::Glyph { text: "\u{1FAD9}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Oval { at: (0.0, 1.0), r: (0.8, 0.1), turn: 0.0, ink: Ink::Second },
];
/// An ice cube in a ring of cold light.
const ICE: &[Mark] = &[
    Mark::Glyph { text: "\u{1F9CA}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.04, ink: Ink::Second },
];
/// Folded hands in a soft halo.
const HANDS: &[Mark] = &[
    Mark::Glyph { text: "\u{1F64F}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.04, ink: Ink::Second },
];
