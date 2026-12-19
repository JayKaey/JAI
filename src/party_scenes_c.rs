//! Songs of Sir's Focus playlist drawn by the scene kit, group C (`party_scenes`).

use super::*;

pub(super) const SONGS: [Song; 6] = [
    // Blitzkrieg Bop (Ramones): a photocopied punk flyer come alive. Black and white xerox stripes
    // slant behind a halftone of dots, a crowd pogoes along the bottom, a row of sneakers hops on
    // every beat, and paper scraps and sparks fly on the chorus' kicks.
    song(
        "blitzkriegbop",
        "ramones",
        look(0xFFFFFF, 0xB4B4AE, 0x898984, 0xCB746C, 0xFFFFFF, 0x7A120C, [0xFFFFFF, 0xE8261C, 0x8C8C88], 0x050505, Air::Grain, Type::Narrow),
        &[style(Kind::Slant), style(Kind::Clippings), style(Kind::Stickers)],
        &[style(Kind::Poster)],
        177.0,
        &[
            Layer { paint: Paint::Stripes { n: 9, angle: 0.5, speed: 0.04 }, colours: [0xB8B8B2, 0x050505], level: Level { intro: 0.9, verse: 0.35, build: 0.5, chorus: 0.8, solo: 1.0, outro: 0.5, beat: 0.15 } },
            Layer { paint: Paint::Dots { size: 0.07 }, colours: [0xE0E0DA, 0x050505], level: Level { intro: 0.7, verse: 0.3, build: 0.4, chorus: 0.6, solo: 0.9, outro: 0.4, beat: 0.4 } },
            Layer { paint: Paint::Scan { gap: 0.02, glitch: 0.5 }, colours: [0xFFFFFF, 0x5E5E5A], level: PEAKS },
            Layer { paint: Paint::Burst { shape: Shape::Confetti, at: (0.0, 0.5), n: 26, size: 0.03, every: 2 }, colours: [0xFFFFFF, 0xE8261C], level: PEAKS },
            Layer { paint: Paint::Crowd { n: 14, height: 0.2 }, colours: [0x0C0C0C, 0x6A6A66], level: STEADY },
            Layer { paint: Paint::Motif { art: SNEAKER, at: (0.0, 0.62), size: 0.22, n: 4, moves: Move::Bob }, colours: [0xFFFFFF, 0xE8261C], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.3 } },
            Layer { paint: Paint::Frame { rim: Rim::Panel, inset: 0.03 }, colours: [0xFFFFFF, 0x050505], level: Level { intro: 0.9, verse: 0.5, build: 0.6, chorus: 0.9, solo: 0.9, outro: 0.6, beat: 0.0 } },
            Layer { paint: Paint::Flash, colours: [0xFFFFFF, 0xFFFFFF], level: PEAKS },
        ],
    ),
    // Should I Stay or Should I Go (The Clash): a city at night split down the middle. A cold half
    // and a hot half of skyline, headlights sweeping in from each side like a night bus passing, and
    // a door that swings on the beat in the middle, never settling.
    song(
        "shouldistayorshouldigo",
        "theclash",
        look(0xFF5442, 0xF4D8D0, 0x92CEC4, 0x14B8AA, 0x021412, 0x7A1E16, [0xFF5442, 0x14B8AA, 0xFFE9B0], 0x040608, Air::Edge, Type::Marker),
        &[style(Kind::Glide), style(Kind::Elastic), style(Kind::Typeset)],
        &[style(Kind::Hinge)],
        113.0,
        &[
            Layer { paint: Paint::Stripes { n: 2, angle: 0.0, speed: 0.0 }, colours: [0x12706A, 0x8A2218], level: STEADY },
            Layer { paint: Paint::Stars { n: 60, drift: 0.002, warp: 0.0 }, colours: [0xFFFFFF, 0x9FE8E0], level: Level { intro: 0.9, verse: 0.5, build: 0.5, chorus: 0.4, solo: 0.8, outro: 0.9, beat: 0.0 } },
            Layer { paint: Paint::Skyline { horizon: 0.6, height: 0.5, seed: 4 }, colours: [0x14B8AA, 0xFF5442], level: STEADY },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Left, spread: 0.7, sweep: 0.1 }, colours: [0x14B8AA, 0x06161A], level: Level { intro: 0.6, verse: 0.5, build: 0.5, chorus: 0.9, solo: 1.0, outro: 0.3, beat: 0.3 } },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Right, spread: 0.7, sweep: -0.1 }, colours: [0xFF5442, 0x3A0F0C], level: Level { intro: 0.6, verse: 0.5, build: 0.5, chorus: 0.9, solo: 1.0, outro: 0.3, beat: 0.3 } },
            Layer { paint: Paint::Fall { shape: Shape::Streak, n: 6, size: 0.05, speed: 1.4, sway: 0.0 }, colours: [0xFFE9B0, 0xFF5442], level: Level { intro: 0.8, verse: 0.4, build: 0.5, chorus: 0.8, solo: 0.9, outro: 0.6, beat: 0.0 } },
            Layer { paint: Paint::Rings { at: (0.0, 0.2), every: 2, reach: 1.2, width: 0.007 }, colours: [0xFF5442, 0x14B8AA], level: PEAKS },
            Layer { paint: Paint::Motif { art: DOOR, at: (0.0, 0.55), size: 0.3, n: 1, moves: Move::Sway }, colours: [0xFFE9B0, 0xFF5442], level: Level { intro: 1.0, verse: 0.7, build: 0.8, chorus: 0.9, solo: 1.0, outro: 0.9, beat: 0.2 } },
        ],
    ),
    // The Kids Aren't Alright (The Offspring): a faded suburb at dusk. Rows of the same grey houses
    // under a drained sky, a street lamp that stutters orange, mist, a drizzle, and a skateboard
    // rolling past on its own while the colour stays out of everything else.
    song(
        "thekidsarentalright",
        "offspring",
        look(0xFF6A1F, 0xBDC0C6, 0x969AA1, 0x7C7F85, 0xEDEDF0, 0x555A63, [0xFF6A1F, 0x8A909A, 0x3C4048], 0x08090B, Air::Haze, Type::Bold),
        &[style(Kind::Glide), style(Kind::Storyboard), style(Kind::Echo)],
        &[style(Kind::Stickers)],
        175.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.45 }, colours: [0x2A2D35, 0x8A8690], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.6, height: 0.2, seed: 9 }, colours: [0xA0A6B0, 0x4A4E56], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.7, height: 0.28, seed: 2 }, colours: [0x70757F, 0x30333A], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.55, -0.1), r: 0.05, bands: 0 }, colours: [0xFF6A1F, 0xFF6A1F], level: Level { intro: 0.9, verse: 0.7, build: 1.0, chorus: 1.2, solo: 1.0, outro: 0.5, beat: 0.8 } },
            Layer { paint: Paint::Fog { n: 6, y: 0.6, size: 0.3, speed: 0.05 }, colours: [0x9A9EA6, 0x3C3F46], level: STEADY },
            Layer { paint: Paint::Rain { n: 70, slant: 0.1, speed: 0.9 }, colours: [0x8A909A, 0x3C4048], level: Level { intro: 0.4, verse: 0.4, build: 0.5, chorus: 0.7, solo: 0.6, outro: 0.5, beat: 0.0 } },
            Layer { paint: Paint::Rings { at: (0.55, -0.1), every: 2, reach: 0.7, width: 0.006 }, colours: [0xFF6A1F, 0x8A909A], level: PEAKS },
            Layer { paint: Paint::Ridge { horizon: 0.9, height: 0.06, rough: 0.0, speed: 0.0, rows: 1 }, colours: [0x15171C, 0x08090B], level: STEADY },
            Layer { paint: Paint::Motif { art: BOARD, at: (0.0, 0.78), size: 0.22, n: 1, moves: Move::March }, colours: [0xFF6A1F, 0xBDC0C6], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9, beat: 0.2 } },
        ],
    ),
    // Feel It Still (Portugal. The Man): retro rebel cool. Sixties op-art rings rush from the middle,
    // a big seventies sun cut into bands sets at the foot (below the words, which are its gold),
    // stripes slide across, and a pair of sunglasses floats, sly and unbothered, tilting with the groove.
    song(
        "feelitstill",
        "portugaltheman",
        look(0xFFC83D, 0xF2E6C8, 0x91CDB8, 0xE8501C, 0xFFF2D6, 0x7A2E0C, [0xE8501C, 0xFFC83D, 0x1FA39A], 0x0A0604, Air::Haze, Type::Retro),
        &[style(Kind::Flex), style(Kind::Typeset), style(Kind::Swing)],
        &[style(Kind::Prism)],
        158.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.55 }, colours: [0x2A0E06, 0xE8501C], level: STEADY },
            Layer { paint: Paint::Tunnel { at: (0.0, 0.0), n: 14, sides: 0, twist: 0.0, speed: 0.25 }, colours: [0x1FA39A, 0xE8501C], level: Level { intro: 0.9, verse: 0.3, build: 0.5, chorus: 0.7, solo: 1.0, outro: 0.5, beat: 0.2 } },
            Layer { paint: Paint::Sun { at: (0.0, 0.72), r: 0.4, bands: 6 }, colours: [0xFFC83D, 0xE8501C], level: STEADY },
            Layer { paint: Paint::Stripes { n: 7, angle: 0.9, speed: 0.06 }, colours: [0x1FA39A, 0x2A0E06], level: Level { intro: 0.5, verse: 0.15, build: 0.3, chorus: 0.5, solo: 0.8, outro: 0.4, beat: 0.15 } },
            Layer { paint: Paint::Dots { size: 0.06 }, colours: [0xFFC83D, 0x0A0604], level: Level { intro: 0.4, verse: 0.15, build: 0.25, chorus: 0.4, solo: 0.7, outro: 0.3, beat: 0.3 } },
            Layer { paint: Paint::Rays { at: (0.0, 0.72), n: 18, turn: 0.1 }, colours: [0xFFC83D, 0xE8501C], level: Level { intro: 0.3, verse: 0.2, build: 0.4, chorus: 0.7, solo: 1.0, outro: 0.3, beat: 0.3 } },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 20, size: 0.03, speed: 0.15, sway: 0.8 }, colours: [0xFFC83D, 0xE8501C], level: Level { intro: 0.6, verse: 0.4, build: 0.5, chorus: 0.7, solo: 0.8, outro: 0.7, beat: 0.0 } },
            Layer { paint: Paint::Motif { art: SHADES, at: (0.0, -0.55), size: 0.25, n: 1, moves: Move::Float }, colours: [0x1B0F0A, 0xFFC83D], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9, beat: 0.1 } },
        ],
    ),
    // GOSSIP (Maneskin, Tom Morello): a glam tabloid red carpet. Red velvet light from the top, spotlights
    // crossing, a pack of photographers whose flashes pop white on the chorus' beats, scraps of
    // gold flung up, and a pair of lips that pulses over the carpet.
    song(
        "gossip",
        "maneskin",
        look(0xFF3D5A, 0xF4C6CE, 0xC78894, 0xD4A537, 0x1A0008, 0x6E0A1E, [0xFF2D55, 0xFFD36B, 0xFFFFFF], 0x120206, Air::Grain, Type::Wide),
        &[style(Kind::Stickers), style(Kind::Scatter), style(Kind::Portal)],
        &[style(Kind::Slant)],
        140.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x5A0A1A, 0x120206], level: STEADY },
            Layer { paint: Paint::Beams { n: 4, from: Edge::Top, spread: 1.1, sweep: 0.15 }, colours: [0xFFD36B, 0xFF2D55], level: Level { intro: 0.7, verse: 0.35, build: 0.6, chorus: 0.9, solo: 1.0, outro: 0.4, beat: 0.3 } },
            Layer { paint: Paint::Fog { n: 4, y: 0.5, size: 0.35, speed: 0.04 }, colours: [0x8A1630, 0x2A0610], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Star, n: 10, size: 0.02, speed: -0.12, sway: 0.5 }, colours: [0xFFD36B, 0xFFFFFF], level: STEADY },
            Layer { paint: Paint::Burst { shape: Shape::Spark, at: (0.0, 0.3), n: 8, size: 0.05, every: 2 }, colours: [0xFFFFFF, 0xFFD36B], level: PEAKS },
            Layer { paint: Paint::Crowd { n: 14, height: 0.16 }, colours: [0x080104, 0x6E0A1E], level: STEADY },
            Layer { paint: Paint::Frame { rim: Rim::Bulbs, inset: 0.025 }, colours: [0xFFD36B, 0xFF2D55], level: Level { intro: 1.0, verse: 0.5, build: 0.7, chorus: 1.0, solo: 1.0, outro: 0.6, beat: 0.5 } },
            Layer { paint: Paint::Motif { art: MOUTH, at: (0.0, 0.55), size: 0.26, n: 1, moves: Move::Pulse }, colours: [0xFF2D55, 0xFFD36B], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9, beat: 0.3 } },
            Layer { paint: Paint::Flash, colours: [0xFFFFFF, 0xFFFFFF], level: PEAKS },
        ],
    ),
    // Feed the Machine (Poor Man's Poison): a steampunk machine hall. A furnace glow behind jagged
    // iron, hexagonal gear rings turning in the dark, steam rising, embers flung up, pistons
    // pumping along the floor on the beat, and a great brass gear in front that never stops.
    song(
        "feedthemachine",
        "poormanspoison",
        look(0xFFB03B, 0xE8D3A8, 0xB99F71, 0xB79064, 0x4A2408, 0x4A2408, [0xFF7A18, 0xC8873A, 0x3FA7A0], 0x0C0704, Air::Grain, Type::Sign),
        &[style(Kind::Slant), style(Kind::Typeset), style(Kind::Scatter)],
        &[style(Kind::Blocks)],
        163.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x1A0C06, 0xC2410C], level: STEADY },
            Layer { paint: Paint::Tunnel { at: (0.0, 0.0), n: 9, sides: 6, twist: 0.35, speed: 0.12 }, colours: [0xE0A050, 0x3FA7A0], level: Level { intro: 1.0, verse: 0.6, build: 0.7, chorus: 0.8, solo: 1.0, outro: 0.5, beat: 0.2 } },
            Layer { paint: Paint::Ridge { horizon: 0.7, height: 0.3, rough: 0.9, speed: 0.01, rows: 2 }, colours: [0x3A2010, 0x120A06], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.0, 0.1), n: 12, turn: 0.12 }, colours: [0xFF7A18, 0xC8873A], level: PEAKS },
            Layer { paint: Paint::Fog { n: 5, y: 0.2, size: 0.3, speed: 0.06 }, colours: [0xB8A890, 0x4A3A2A], level: Level { intro: 0.6, verse: 0.4, build: 0.5, chorus: 0.7, solo: 0.8, outro: 0.6, beat: 0.0 } },
            Layer { paint: Paint::Fall { shape: Shape::Ember, n: 36, size: 0.02, speed: -0.3, sway: 0.4 }, colours: [0xFF7A18, 0xFFD36B], level: STEADY },
            Layer { paint: Paint::Bars { n: 10, edge: Edge::Bottom, height: 0.4, both: false }, colours: [0xC8873A, 0x3A2010], level: STEADY },
            Layer { paint: Paint::Motif { art: GEAR, at: (0.0, -0.5), size: 0.4, n: 1, moves: Move::Spin }, colours: [0xFFB03B, 0x3FA7A0], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9, beat: 0.1 } },
            Layer { paint: Paint::Flash, colours: [0xFF7A18, 0xFF7A18], level: PEAKS },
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
