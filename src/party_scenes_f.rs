//! Songs of Sir's Focus playlist drawn by the scene kit, group F (`party_scenes`).

use super::*;

/// The emblem's own: it holds the eye in the intro and the breaks and keeps its place under words.
const EMBLEM: Level = Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8 };
/// Faint behind the verses, fuller in the chorus and the breaks.
const SOFT: Level = Level { intro: 0.8, verse: 0.4, build: 0.6, chorus: 0.9, solo: 1.0, outro: 0.6 };

pub(super) const SONGS: [Song; 6] = [
    // Cupid (FIFTY FIFTY): a pastel dawn, the words large in a serif at the top. Lilac mist rolls
    // along the foot of the sky, a few petals drift down at the sides and the great heart with its
    // arrow floats in a soft pool of rose light at the lower right; the chorus brightens the mist.
    song(
        "cupid",
        "fiftyfifty",
        look(0xFF8FC8, 0xE3C8FF, 0xBFA2EB, 0xFF6FB5, 0x1A0A24, 0x8A3F8F, [0xFF8FC8, 0xB9A0FF, 0xFFD1E8], 0x0E0814, Air::Haze, Type::Serif),
        &[style(Kind::Constellation)],
        &[style(Kind::Flex)],
        Stage::High,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.95 }, colours: [0x3A2060, 0xB0509A], level: STEADY },
            Layer { paint: Paint::Light { at: (0.6, 0.6), r: 0.55 }, colours: [0xFF8FC8, 0x7A3A8A], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.75, size: 0.4, speed: 0.025 }, colours: [0xB9A0FF, 0xFFB8DC], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 24, size: 0.03, speed: 0.08, sway: 0.8 }, colours: [0xFFB8DC, 0xFFFFFF], level: SOFT },
            Layer { paint: Paint::Motif { art: CUPID, at: (0.62, 0.55), size: 0.34, n: 1, moves: Move::Float }, colours: [0xFF8FC8, 0xFFD1E8], level: EMBLEM },
        ],
    ),
    // Attention (Charlie Puth): a night street seen through a rainy window, the words flush left in
    // a plain column. Blurred teal and red lights swim at the right behind the drops and a magnet
    // hangs in the dark; the rain thickens in the chorus.
    song(
        "attention",
        "charlieputh",
        look(0x3DF2E0, 0x9ADAD6, 0x72A2A4, 0xE63950, 0xFFF0F0, 0x7A1428, [0x3DF2E0, 0xE63950, 0x2A5A7A], 0x040A0C, Air::Edge, Type::Bold),
        &[style(Kind::FollowFocus)],
        &[style(Kind::Echo)],
        Stage::Left,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x06222A, 0x4A1020], level: STEADY },
            Layer { paint: Paint::Light { at: (0.75, -0.1), r: 0.5 }, colours: [0x3DF2E0, 0x0B3A44], level: STEADY },
            Layer { paint: Paint::Light { at: (0.5, 0.5), r: 0.4 }, colours: [0xE63950, 0x4A1020], level: STEADY },
            Layer { paint: Paint::Rain { n: 80, slant: 0.1, speed: 0.7 }, colours: [0x9ADAD6, 0x3DF2E0], level: Level { intro: 0.7, verse: 0.7, build: 0.9, chorus: 1.3, solo: 1.0, outro: 0.6 } },
            Layer { paint: Paint::Fog { n: 4, y: 0.8, size: 0.35, speed: 0.03 }, colours: [0x1C4A58, 0x7A1428], level: STEADY },
            Layer { paint: Paint::Motif { art: MAGNET, at: (0.72, -0.1), size: 0.26, n: 1, moves: Move::Still }, colours: [0xE63950, 0x3DF2E0], level: EMBLEM },
        ],
    ),
    // GODS (League of Legends, NewJeans): a championship arena, centred and symmetrical. A rig of
    // stage lamps throws gold light under a vault of stars, the lamps burn brighter in the chorus
    // and the trophy stands small in the high corner.
    song(
        "gods",
        "newjeans",
        look(0xFFD56A, 0xBBD2FF, 0x8BA5E0, 0xC9972B, 0x07122E, 0x1B3A8A, [0xFFD56A, 0x4A7CFF, 0xEAF2FF], 0x040612, Air::Clear, Type::Serif),
        &[style(Kind::Constellation)],
        &[style(Kind::Prism)],
        Stage::Whole,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x0A1A5A, 0x2A4FB0], level: STEADY },
            Layer { paint: Paint::Stars { n: 100, drift: 0.002 }, colours: [0xFFFFFF, 0xBBD2FF], level: STEADY },
            Layer { paint: Paint::Truss { lamps: 6 }, colours: [0xFFD56A, 0x4A7CFF], level: Level { intro: 0.5, verse: 0.3, build: 0.6, chorus: 1.0, solo: 1.0, outro: 0.4 } },
            Layer { paint: Paint::Vignette { reach: 0.5 }, colours: [0x0A1A5A, 0x040612], level: STEADY },
            Layer { paint: Paint::Motif { art: TROPHY, at: (0.82, -0.7), size: 0.13, n: 1, moves: Move::Still }, colours: [0xFFD56A, 0xEAF2FF], level: EMBLEM },
        ],
    ),
    // Luxury (Azealia Banks): black marble veined with gold, the words large low in the frame.
    // One soft light falls from above, a ring with its stone turns slowly in it, and the edges
    // fall away to black.
    song(
        "luxury",
        "azealiabanks",
        look(0xFFC93C, 0xD9B66A, 0xAA8B45, 0xFFC93C, 0x120C00, 0x5C1033, [0xFF9A00, 0xFFF1B0, 0x5C1033], 0x080406, Air::Grain, Type::Wide),
        &[style(Kind::Poster)],
        &[style(Kind::Prism)],
        Stage::Low,
        Exit::Back,
        &[
            Layer { paint: Paint::Marble { veins: 7 }, colours: [0xFFC93C, 0x5C1033], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, -0.45), r: 0.5 }, colours: [0xFFC93C, 0x6A4A0A], level: STEADY },
            Layer { paint: Paint::Vignette { reach: 0.45 }, colours: [0x1A1204, 0x080406], level: STEADY },
            Layer { paint: Paint::Motif { art: RING, at: (0.0, -0.45), size: 0.3, n: 1, moves: Move::Spin }, colours: [0xFFC93C, 0xFFF1B0], level: EMBLEM },
        ],
    ),
    // LET THE WORLD BURN (Chris Grey): the words heavy at the top of the screen over a low wall of
    // flame. Heat shimmers above the fire, embers rise without end and the sky glows red; in the
    // chorus the flames stand higher.
    song(
        "lettheworldburn",
        "chrisgrey",
        look(0xFFC08A, 0xE8A58A, 0xB1705D, 0xDA6261, 0xFFEFE0, 0x6A0A14, [0xE0182D, 0xFF6A00, 0xFFB347], 0x0C0303, Air::Haze, Type::Heavy),
        &[style(Kind::Stomp)],
        &[style(Kind::Recoil)],
        Stage::High,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x1A0306, 0xC8102E], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, 0.95), r: 0.8 }, colours: [0xFF6A00, 0x8A0A1E], level: STEADY },
            Layer { paint: Paint::Ribbons { n: 3, y: 0.85, waves: 3.0, speed: 0.08 }, colours: [0xFF6A00, 0xE0182D], level: Level { intro: 0.7, verse: 0.6, build: 0.9, chorus: 1.2, solo: 1.0, outro: 0.6 } },
            Layer { paint: Paint::Fog { n: 6, y: 0.55, size: 0.35, speed: 0.05 }, colours: [0x5A1010, 0xFF6A00], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Ember, n: 50, size: 0.022, speed: -0.16, sway: 0.7 }, colours: [0xFF8A2A, 0xFFB347], level: STEADY },
            Layer { paint: Paint::Motif { art: FIRE, at: (0.0, 0.84), size: 0.16, n: 6, moves: Move::Still }, colours: [0xFF6A00, 0xFFD27A], level: EMBLEM },
        ],
    ),
    // Shadow (Livingston): moonlit loneliness, nearly empty. A full silver moon in the high left
    // corner, a few stars and low mist; a lone figure stands at the left and its long shadow
    // stretches away, the words stand clear at the right; the moon's halo widens in the chorus.
    song(
        "shadow",
        "livingston",
        look(0xDCE6FF, 0x9AA6D6, 0x727CB0, 0x8C96E8, 0x080A1E, 0x2A2F7A, [0xAEB9FF, 0x4B4FD0, 0xE8EEFF], 0x04050C, Air::Edge, Type::Narrow),
        &[style(Kind::FollowFocus)],
        &[style(Kind::Echo)],
        Stage::Right,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x0A0C2E, 0x2A2F7A], level: STEADY },
            Layer { paint: Paint::Stars { n: 70, drift: 0.002 }, colours: [0xFFFFFF, 0xAEB9FF], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.6, -0.55), r: 0.6 }, colours: [0xAEB9FF, 0x2A2F7A], level: Level { intro: 0.7, verse: 0.6, build: 0.8, chorus: 1.1, solo: 1.0, outro: 0.7 } },
            Layer { paint: Paint::Sun { at: (-0.6, -0.55), r: 0.2, bands: 0 }, colours: [0xEAF0FF, 0x8C96E8], level: STEADY },
            Layer { paint: Paint::Fog { n: 7, y: 0.72, size: 0.35, speed: 0.03 }, colours: [0x4B4FD0, 0xAEB9FF], level: STEADY },
            Layer { paint: Paint::Vignette { reach: 0.45 }, colours: [0x0A0C2E, 0x04050C], level: STEADY },
            Layer { paint: Paint::Motif { art: SHADOW, at: (-0.6, 0.55), size: 0.3, n: 1, moves: Move::Still }, colours: [0xDCE6FF, 0x4B4FD0], level: Level { intro: 1.0, verse: 0.9, build: 0.9, chorus: 1.0, solo: 1.0, outro: 1.0 } },
        ],
    ),
];

/// A heart with its arrow.
const CUPID: &[Mark] = &[Mark::Glyph { text: "\u{1F498}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// A magnet, and a ring of pull about its poles.
const MAGNET: &[Mark] = &[
    Mark::Glyph { text: "\u{1F9F2}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.03, ink: Ink::Second },
];

/// A trophy.
const TROPHY: &[Mark] = &[Mark::Glyph { text: "\u{1F3C6}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// A ring with its stone.
const RING: &[Mark] = &[Mark::Glyph { text: "\u{1F48D}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// A flame.
const FIRE: &[Mark] = &[Mark::Glyph { text: "\u{1F525}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// A lone figure and its long shadow stretching along the ground.
const SHADOW: &[Mark] = &[
    Mark::Shape { pts: &[(0.3, 0.85), (2.6, 0.95), (2.6, 1.05), (0.3, 1.0)], ink: Ink::Second },
    Mark::Glyph { text: "\u{1F464}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
];
