//! Songs of Sir's Focus playlist drawn by the scene kit, group F (`party_scenes`).

use super::*;

const HEARTY: Level = Level { intro: 0.7, verse: 0.7, build: 0.9, chorus: 1.2, solo: 1.0, outro: 0.5, beat: 0.25 };

pub(super) const SONGS: [Song; 6] = [
    // Cupid (FIFTY FIFTY): a pastel sky of soft lilac clouds. Petals and little hearts drift down,
    // sparkles twinkle, and on every second beat a ring of pink light spreads from the great heart
    // with its arrow that bobs in the middle; in the chorus the hearts burst and the sky glows.
    song(
        "cupid",
        "fiftyfifty",
        look(0xFF8FC8, 0xE3C8FF, 0xBFA2EB, 0xFF6FB5, 0x1A0A24, 0x8A3F8F, [0xFF8FC8, 0xB9A0FF, 0xFFD1E8], 0x0E0814, Air::Haze, Type::Bold),
        &[style(Kind::Glide), style(Kind::Echo), style(Kind::Scatter), style(Kind::Portal)],
        &[style(Kind::Elastic)],
        120.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x3A2060, 0xB0509A], level: STEADY },
            Layer { paint: Paint::Stars { n: 70, drift: 0.003, warp: 0.0 }, colours: [0xFFFFFF, 0xFFD1E8], level: Level { intro: 1.0, verse: 0.5, build: 0.6, chorus: 0.7, solo: 0.9, outro: 1.0, beat: 0.0 } },
            Layer { paint: Paint::Fog { n: 8, y: 0.55, size: 0.38, speed: 0.03 }, colours: [0xB9A0FF, 0xFFB8DC], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 36, size: 0.03, speed: 0.1, sway: 0.8 }, colours: [0xFFB8DC, 0xFFFFFF], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Heart, n: 16, size: 0.035, speed: -0.07, sway: 0.5 }, colours: [0xFF6FB5, 0xFFD1E8], level: HEARTY },
            Layer { paint: Paint::Rings { at: (0.0, 0.0), every: 2, reach: 1.2, width: 0.01 }, colours: [0xFF8FC8, 0xB9A0FF], level: PEAKS },
            Layer { paint: Paint::Burst { shape: Shape::Heart, at: (0.0, 0.5), n: 14, size: 0.04, every: 4 }, colours: [0xFF6FB5, 0xFFD1E8], level: PEAKS },
            Layer { paint: Paint::Motif { art: CUPID, at: (0.0, -0.5), size: 0.34, n: 1, moves: Move::Bob }, colours: [0xFF8FC8, 0xFFD1E8], level: Level { intro: 1.0, verse: 0.9, build: 1.0, chorus: 1.1, solo: 1.0, outro: 0.8, beat: 0.25 } },
        ],
    ),
    // Attention (Charlie Puth): a city at night seen through rain on glass. Blurred lights glow
    // behind the drops, teal and red; sparks are pulled across the street towards a magnet that
    // pulses in the dark, and in the chorus the rain thickens and the signs flare.
    song(
        "attention",
        "charlieputh",
        look(0x3DF2E0, 0x9ADAD6, 0x72A2A4, 0xE63950, 0xFFF0F0, 0x7A1428, [0x3DF2E0, 0xE63950, 0x2A5A7A], 0x040A0C, Air::Edge, Type::Narrow),
        &[style(Kind::Typeset), style(Kind::Script), style(Kind::Storyboard)],
        &[style(Kind::Stardust)],
        100.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x06222A, 0x4A1020], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.95, height: 0.7, seed: 7 }, colours: [0x0B3A44, 0xE63950], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Bubble, n: 22, size: 0.07, speed: 0.01, sway: 0.2 }, colours: [0xE63950, 0x3DF2E0], level: Level { intro: 0.9, verse: 0.5, build: 0.6, chorus: 0.8, solo: 0.9, outro: 0.8, beat: 0.1 } },
            Layer { paint: Paint::Fog { n: 5, y: 0.75, size: 0.35, speed: 0.03 }, colours: [0x1C4A58, 0x7A1428], level: STEADY },
            Layer { paint: Paint::Rain { n: 90, slant: 0.12, speed: 0.9 }, colours: [0x9ADAD6, 0x3DF2E0], level: Level { intro: 0.7, verse: 0.7, build: 0.9, chorus: 1.3, solo: 1.0, outro: 0.6, beat: 0.05 } },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 18, size: 0.03, speed: 0.15, sway: 0.7 }, colours: [0xFF6A7A, 0x3DF2E0], level: PEAKS },
            Layer { paint: Paint::Rings { at: (0.0, -0.45), every: 2, reach: 1.0, width: 0.008 }, colours: [0xE63950, 0x3DF2E0], level: PEAKS },
            Layer { paint: Paint::Motif { art: MAGNET, at: (0.0, -0.5), size: 0.3, n: 1, moves: Move::Pulse }, colours: [0xE63950, 0x3DF2E0], level: Level { intro: 1.0, verse: 0.9, build: 1.0, chorus: 1.1, solo: 1.0, outro: 0.8, beat: 0.2 } },
        ],
    ),
    // GODS (League of Legends, NewJeans): a world championship's arena. Beams of light cross a
    // sky of stars over a crowd of raised hands, gold ribbons wave, and a trophy rises and floats
    // above its pedestal of rays; in the chorus the arena blazes and gold glitter pours down.
    song(
        "gods",
        "newjeans",
        look(0xFFD56A, 0xBBD2FF, 0x8BA5E0, 0xC9972B, 0x07122E, 0x1B3A8A, [0xFFD56A, 0x4A7CFF, 0xEAF2FF], 0x040612, Air::Clear, Type::Serif),
        &[style(Kind::Iris), style(Kind::Glide), style(Kind::Constellation)],
        &[style(Kind::Poster)],
        73.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x0A1A5A, 0x2A4FB0], level: STEADY },
            Layer { paint: Paint::Stars { n: 100, drift: 0.002, warp: 0.0 }, colours: [0xFFFFFF, 0xBBD2FF], level: STEADY },
            Layer { paint: Paint::Beams { n: 5, from: Edge::Top, spread: 1.4, sweep: 0.1 }, colours: [0xBBD2FF, 0xFFD56A], level: Level { intro: 0.4, verse: 0.4, build: 0.7, chorus: 1.0, solo: 1.0, outro: 0.4, beat: 0.3 } },
            Layer { paint: Paint::Rays { at: (0.0, 0.1), n: 14, turn: 0.05 }, colours: [0xFFD56A, 0x4A7CFF], level: Level { intro: 0.3, verse: 0.15, build: 0.4, chorus: 0.9, solo: 1.0, outro: 0.3, beat: 0.2 } },
            Layer { paint: Paint::Ribbons { n: 3, y: 0.55, waves: 1.5, speed: 0.12 }, colours: [0xFFD56A, 0xC9972B], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 40, size: 0.025, speed: 0.12, sway: 0.5 }, colours: [0xFFD56A, 0xFFFFFF], level: PEAKS },
            Layer { paint: Paint::Rings { at: (0.0, 0.1), every: 4, reach: 1.3, width: 0.008 }, colours: [0xFFD56A, 0x4A7CFF], level: PEAKS },
            Layer { paint: Paint::Motif { art: TROPHY, at: (0.0, -0.5), size: 0.34, n: 1, moves: Move::Float }, colours: [0xFFD56A, 0xEAF2FF], level: Level { intro: 1.0, verse: 0.9, build: 1.0, chorus: 1.1, solo: 1.0, outro: 0.8, beat: 0.1 } },
            Layer { paint: Paint::Crowd { n: 22, height: 0.18 }, colours: [0x050A24, 0x2A4FB0], level: STEADY },
        ],
    ),
    // Luxury (Azealia Banks): a club in black and gold. Coins and cut gems rain through beams of
    // gold, glitter sparks, a stage's bars rise with the bass, and on every fourth beat gems burst
    // from the floor; a great ring with its stone turns in the middle and flashes in the chorus.
    song(
        "luxury",
        "azealiabanks",
        look(0xFFC93C, 0xD9B66A, 0xAA8B45, 0xFFC93C, 0x120C00, 0x5C1033, [0xFF9A00, 0xFFF1B0, 0x5C1033], 0x080406, Air::Grain, Type::Wide),
        &[style(Kind::Echo), style(Kind::Slant), style(Kind::Typeset)],
        &[style(Kind::Prism)],
        122.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.4 }, colours: [0x1A1204, 0x6A4A0A], level: STEADY },
            Layer { paint: Paint::Beams { n: 4, from: Edge::Top, spread: 1.0, sweep: 0.15 }, colours: [0xFFC93C, 0xFFF1B0], level: Level { intro: 0.5, verse: 0.3, build: 0.7, chorus: 1.0, solo: 1.0, outro: 0.4, beat: 0.3 } },
            Layer { paint: Paint::Bars { n: 28, edge: Edge::Bottom, height: 0.3, both: false }, colours: [0x7A5200, 0xFFC93C], level: Level { intro: 0.4, verse: 0.35, build: 0.6, chorus: 0.9, solo: 1.0, outro: 0.4, beat: 0.2 } },
            Layer { paint: Paint::Fall { shape: Shape::Coin, n: 20, size: 0.045, speed: 0.3, sway: 0.3 }, colours: [0xFFC93C, 0xFFF1B0], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Gem, n: 14, size: 0.04, speed: 0.25, sway: 0.4 }, colours: [0xFFF1B0, 0xFF9AD0], level: HEARTY },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 50, size: 0.02, speed: 0.1, sway: 0.6 }, colours: [0xFFFFFF, 0xFFC93C], level: STEADY },
            Layer { paint: Paint::Burst { shape: Shape::Gem, at: (0.0, 0.9), n: 12, size: 0.04, every: 4 }, colours: [0xFFF1B0, 0xFFC93C], level: PEAKS },
            Layer { paint: Paint::Motif { art: RING, at: (0.0, -0.5), size: 0.32, n: 1, moves: Move::Spin }, colours: [0xFFC93C, 0xFFF1B0], level: Level { intro: 1.0, verse: 0.9, build: 1.0, chorus: 1.1, solo: 1.0, outro: 0.8, beat: 0.2 } },
            Layer { paint: Paint::Flash, colours: [0xFFC93C, 0xFFC93C], level: PEAKS },
        ],
    ),
    // LET THE WORLD BURN (Chris Grey): a dark inferno. A blood-red sun sinks behind black mountains
    // on a burning horizon, smoke rolls over them, embers and sparks rise without end, and flames
    // light the bottom with the bass; in the chorus the sky flares and the fire swells.
    song(
        "lettheworldburn",
        "chrisgrey",
        look(0xFFC08A, 0xE8A58A, 0xB1705D, 0xDA6261, 0xFFEFE0, 0x6A0A14, [0xE0182D, 0xFF6A00, 0xFFB347], 0x0C0303, Air::Haze, Type::Brush),
        &[style(Kind::Glide), style(Kind::Typeset), style(Kind::Scatter)],
        &[style(Kind::Mosaic)],
        93.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x1A0306, 0xC8102E], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.0, 0.42), r: 0.3, bands: 0 }, colours: [0xB03000, 0x8A0A1E], level: Level { intro: 0.6, verse: 0.5, build: 0.7, chorus: 0.6, solo: 1.0, outro: 0.7, beat: 0.1 } },
            Layer { paint: Paint::Ridge { horizon: 0.55, height: 0.25, rough: 0.9, speed: 0.01, rows: 3 }, colours: [0xFF6A00, 0x120304], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.3, size: 0.35, speed: 0.05 }, colours: [0x5A1010, 0xFF6A00], level: STEADY },
            Layer { paint: Paint::Beams { n: 5, from: Edge::Bottom, spread: 1.3, sweep: 0.08 }, colours: [0xFF6A00, 0xE0182D], level: Level { intro: 0.4, verse: 0.2, build: 0.6, chorus: 1.0, solo: 1.0, outro: 0.4, beat: 0.3 } },
            Layer { paint: Paint::Fall { shape: Shape::Ember, n: 70, size: 0.025, speed: -0.2, sway: 0.7 }, colours: [0xFF8A2A, 0xFFB347], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 30, size: 0.02, speed: -0.35, sway: 0.4 }, colours: [0xFFE0A0, 0xFF6A00], level: PEAKS },
            Layer { paint: Paint::Motif { art: FIRE, at: (0.0, -0.5), size: 0.34, n: 1, moves: Move::Pulse }, colours: [0xFF6A00, 0xFFD27A], level: Level { intro: 1.0, verse: 0.9, build: 1.0, chorus: 1.1, solo: 1.0, outro: 0.8, beat: 0.25 } },
            Layer { paint: Paint::Flash, colours: [0xE0182D, 0xE0182D], level: PEAKS },
        ],
    ),
    // Shadow (Livingston): moonlit loneliness. A full silver moon over indigo hills, mist rolling
    // low, stars barely moving; a lone figure stands on the hill and its long shadow stretches
    // away; on the beat a ring of moonlight runs out, and in the chorus the moon blooms.
    song(
        "shadow",
        "livingston",
        look(0xDCE6FF, 0x9AA6D6, 0x727CB0, 0x8C96E8, 0x080A1E, 0x2A2F7A, [0xAEB9FF, 0x4B4FD0, 0xE8EEFF], 0x04050C, Air::Edge, Type::Heavy),
        &[style(Kind::Glide), style(Kind::FollowFocus), style(Kind::Scatter)],
        &[style(Kind::Orbit)],
        140.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x0A0C2E, 0x2A2F7A], level: STEADY },
            Layer { paint: Paint::Stars { n: 80, drift: 0.002, warp: 0.0 }, colours: [0xFFFFFF, 0xAEB9FF], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.55, -0.55), r: 0.22, bands: 0 }, colours: [0xEAF0FF, 0x8C96E8], level: Level { intro: 0.9, verse: 0.8, build: 0.9, chorus: 1.1, solo: 1.0, outro: 0.8, beat: 0.1 } },
            Layer { paint: Paint::Rings { at: (0.55, -0.55), every: 4, reach: 1.1, width: 0.006 }, colours: [0xAEB9FF, 0x4B4FD0], level: PEAKS },
            Layer { paint: Paint::Ridge { horizon: 0.62, height: 0.2, rough: 0.2, speed: 0.01, rows: 3 }, colours: [0x4B4FD0, 0x070820], level: STEADY },
            Layer { paint: Paint::Fog { n: 7, y: 0.7, size: 0.35, speed: 0.04 }, colours: [0x4B4FD0, 0xAEB9FF], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 30, size: 0.012, speed: -0.03, sway: 0.8 }, colours: [0xDCE6FF, 0xAEB9FF], level: STEADY },
            Layer { paint: Paint::Motif { art: SHADOW, at: (-0.5, 0.42), size: 0.44, n: 1, moves: Move::Still }, colours: [0xDCE6FF, 0x4B4FD0], level: Level { intro: 1.0, verse: 0.9, build: 0.9, chorus: 1.0, solo: 1.0, outro: 1.0, beat: 0.05 } },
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
