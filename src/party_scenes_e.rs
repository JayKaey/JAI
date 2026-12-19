//! Songs of Sir's Focus playlist drawn by the scene kit, group E (`party_scenes`).

use super::*;

/// Builds through the intro, quiet in the verses, up in the chorus, full in the solo, gone at the end.
const LIFT: Level = Level { intro: 0.5, verse: 0.35, build: 0.7, chorus: 1.1, solo: 1.0, outro: 0.25, beat: 0.3 };
/// A little more of itself everywhere, most of all in the chorus.
const WARM: Level = Level { intro: 0.6, verse: 0.55, build: 0.75, chorus: 1.0, solo: 0.9, outro: 0.4, beat: 0.15 };

pub(super) const SONGS: [Song; 6] = [
    // Oh No! (MARINA): a pastel computer error. Pink and mint windows of a fake desktop frame the
    // screen, pixels and gems of glitter fall, the picture tears sideways on the kicks, and a gem
    // bobs in the corner like an icon that will not be closed.
    song(
        "ohno",
        "marina",
        look(0xFF7AC8, 0xBFF5E0, 0xA5B0BD, 0xFF5FA8, 0x14081A, 0x2A9D8F, [0xFF5FA8, 0x7FFFD4, 0xB48CFF], 0x0A0610, Air::Clear, Type::Wide),
        &[style(Kind::Portal), style(Kind::Typeset), style(Kind::Echo)],
        &[style(Kind::Stickers)],
        127.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x2A0E3A, 0x0E3A34], level: WARM },
            Layer { paint: Paint::Dots { size: 0.1 }, colours: [0x7FFFD4, 0xFF5FA8], level: Level { intro: 0.4, verse: 0.15, build: 0.4, chorus: 0.6, solo: 0.8, outro: 0.3, beat: 0.5 } },
            Layer { paint: Paint::Fall { shape: Shape::Pixel, n: 40, size: 0.03, speed: 0.18, sway: 0.1 }, colours: [0xFF8AD8, 0x7FFFD4], level: WARM },
            Layer { paint: Paint::Scan { gap: 0.02, glitch: 0.6 }, colours: [0xFF5FA8, 0x7FFFD4], level: PEAKS },
            Layer { paint: Paint::Frame { rim: Rim::Panel, inset: 0.03 }, colours: [0xFF8AD8, 0x7FFFD4], level: WARM },
            Layer { paint: Paint::Fall { shape: Shape::Gem, n: 14, size: 0.04, speed: 0.12, sway: 0.5 }, colours: [0xFFB8EC, 0xB8FFE8], level: LIFT },
            Layer { paint: Paint::Burst { shape: Shape::Spark, at: (0.0, 0.0), n: 22, size: 0.035, every: 4 }, colours: [0xFFFFFF, 0xFF8AD8], level: PEAKS },
            Layer { paint: Paint::Motif { art: GEM, at: (0.68, -0.55), size: 0.3, n: 1, moves: Move::Bob }, colours: [0xFF7AC8, 0x7FFFD4], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.25 } },
            Layer { paint: Paint::Flash, colours: [0xFF5FA8, 0x7FFFD4], level: PEAKS },
        ],
    ),
    // You Make My Dreams (Daryl Hall & John Oates): an eighties daydream. A blue sky with slow
    // clouds, a low sun and rolling green hills, sparkles and confetti everywhere, and a rainbow
    // that hops on every beat; in the chorus rays turn behind it.
    song(
        "youmakemydreams",
        "darylhall",
        look(0xFFD84A, 0xFFFFFF, 0xB6C7EC, 0xFF7A3C, 0x1A0A00, 0x1B3C9A, [0x3C8CFF, 0xFFD84A, 0xFF6FA8], 0x04081A, Air::Haze, Type::Retro),
        &[style(Kind::Elastic), style(Kind::Scatter), style(Kind::Glide)],
        &[style(Kind::Flex)],
        167.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x1C5CD0, 0x7CC4FF], level: Level { intro: 1.1, verse: 1.0, build: 1.1, chorus: 1.3, solo: 1.3, outro: 0.8, beat: 0.0 } },
            Layer { paint: Paint::Rays { at: (0.0, 0.7), n: 14, turn: 0.15 }, colours: [0xFFD84A, 0xFF9AC8], level: LIFT },
            Layer { paint: Paint::Sun { at: (-0.66, 0.6), r: 0.2, bands: 0 }, colours: [0xFFF0A0, 0xFFB03C], level: STEADY },
            Layer { paint: Paint::Fog { n: 8, y: -0.55, size: 0.4, speed: 0.05 }, colours: [0xFFFFFF, 0xDCEBFF], level: Level { intro: 1.5, verse: 1.2, build: 1.2, chorus: 1.0, solo: 1.5, outro: 1.4, beat: 0.0 } },
            Layer { paint: Paint::Ridge { horizon: 0.8, height: 0.12, rough: 0.0, speed: 0.03, rows: 3 }, colours: [0x3CC87A, 0x0A2A24], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 24, size: 0.03, speed: 0.07, sway: 0.4 }, colours: [0xFFFFFF, 0xFFE27A], level: WARM },
            Layer { paint: Paint::Fall { shape: Shape::Confetti, n: 40, size: 0.025, speed: 0.2, sway: 0.7 }, colours: [0xFF6FA8, 0x3CC8FF], level: LIFT },
            Layer { paint: Paint::Burst { shape: Shape::Star, at: (0.0, 0.6), n: 18, size: 0.035, every: 2 }, colours: [0xFFD84A, 0xFFFFFF], level: PEAKS },
            Layer { paint: Paint::Motif { art: RAINBOW, at: (0.74, -0.58), size: 0.3, n: 1, moves: Move::Bob }, colours: [0xFF6FA8, 0xFFD84A], level: Level { intro: 1.0, verse: 0.9, build: 1.0, chorus: 1.1, solo: 1.0, outro: 0.8, beat: 0.3 } },
        ],
    ),
    // Don't Stop The Music (Rihanna): a packed club. Green and red lasers sweep from the ceiling
    // over a crowd of raised hands, the music's bars stand at the foot, strobes flash on the drops,
    // and one great note pulses above the dance floor; in the break it takes the middle.
    song(
        "dontstopthemusic",
        "rihanna",
        look(0x39FFB0, 0xE8FFF6, 0x99BDB0, 0xFF2D55, 0xFFFFFF, 0x0A5A44, [0x39FFB0, 0xFF2D55, 0x2D8CFF], 0x040808, Air::Edge, Type::Narrow),
        &[style(Kind::Rush), style(Kind::Slant), style(Kind::Echo)],
        &[style(Kind::Equaliser)],
        123.0,
        &[
            Layer { paint: Paint::Sky { horizon: 1.0 }, colours: [0x03140E, 0x140410], level: WARM },
            Layer { paint: Paint::Beams { n: 5, from: Edge::Top, spread: 1.4, sweep: 0.1 }, colours: [0x2D8CFF, 0x39FFB0], level: LIFT },
            Layer { paint: Paint::Lasers { n: 9, at: (0.0, -1.05), spread: 2.0, sweep: 0.2 }, colours: [0x39FFB0, 0xFF2D55], level: Level { intro: 0.8, verse: 0.3, build: 0.7, chorus: 1.1, solo: 1.1, outro: 0.4, beat: 0.2 } },
            Layer { paint: Paint::Fog { n: 6, y: 0.5, size: 0.35, speed: 0.05 }, colours: [0x1A3A5A, 0x5A1A3A], level: STEADY },
            Layer { paint: Paint::Rings { at: (0.0, 0.85), every: 2, reach: 1.4, width: 0.006 }, colours: [0x39FFB0, 0xFF2D55], level: PEAKS },
            Layer { paint: Paint::Fall { shape: Shape::Note, n: 16, size: 0.04, speed: -0.12, sway: 0.5 }, colours: [0xE8FFF6, 0x39FFB0], level: LIFT },
            Layer { paint: Paint::Bars { n: 28, edge: Edge::Bottom, height: 0.3, both: false }, colours: [0x39FFB0, 0x2D8CFF], level: WARM },
            Layer { paint: Paint::Crowd { n: 14, height: 0.22 }, colours: [0x050A0A, 0x0A1A18], level: STEADY },
            Layer { paint: Paint::Motif { art: NOTE, at: (0.7, -0.5), size: 0.34, n: 1, moves: Move::Pulse }, colours: [0x39FFB0, 0xFF2D55], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.35 } },
            Layer { paint: Paint::Flash, colours: [0xFFFFFF, 0xFFFFFF], level: PEAKS },
        ],
    ),
    // Locked out of Heaven (Bruno Mars): golden gates in the clouds. Bars of gold stand like a gate
    // before a dawn of heavenly rays, gold clouds roll below, motes of light climb, and a padlock
    // swings from the top; in the chorus the gates glare and the rays turn faster.
    song(
        "lockedoutofheaven",
        "brunomars",
        look(0xFFD36A, 0xFFF3D6, 0xC5B493, 0xE0A030, 0x1A1000, 0x2A3A6A, [0xFFF3D6, 0xFFB347, 0x7FA8FF], 0x06070E, Air::Clear, Type::Wide),
        &[style(Kind::Glide), style(Kind::Iris), style(Kind::Hinge)],
        &[style(Kind::Prism)],
        144.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.85 }, colours: [0x1A1004, 0x8A5A10], level: WARM },
            Layer { paint: Paint::Rays { at: (0.0, 0.1), n: 18, turn: 0.08 }, colours: [0xFFF0C0, 0xFFC040], level: Level { intro: 0.9, verse: 0.2, build: 0.5, chorus: 0.7, solo: 1.0, outro: 0.5, beat: 0.2 } },
            Layer { paint: Paint::Fog { n: 9, y: 0.7, size: 0.4, speed: 0.04 }, colours: [0xFFF3D6, 0xFFD36A], level: Level { intro: 1.4, verse: 1.1, build: 1.2, chorus: 1.3, solo: 1.5, outro: 1.2, beat: 0.0 } },
            Layer { paint: Paint::Ridge { horizon: 0.9, height: 0.14, rough: 0.0, speed: 0.02, rows: 3 }, colours: [0xFFE9B0, 0x4A3208], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 50, size: 0.012, speed: -0.06, sway: 0.4 }, colours: [0xFFF3D6, 0xFFD36A], level: WARM },
            Layer { paint: Paint::Burst { shape: Shape::Spark, at: (0.0, -0.5), n: 20, size: 0.03, every: 4 }, colours: [0xFFFFFF, 0xFFD36A], level: PEAKS },
            Layer { paint: Paint::Rings { at: (0.0, -0.55), every: 4, reach: 1.0, width: 0.006 }, colours: [0xFFD36A, 0xFFF3D6], level: PEAKS },
            Layer { paint: Paint::Motif { art: LOCK, at: (0.74, -0.55), size: 0.32, n: 1, moves: Move::Sway }, colours: [0xFFD36A, 0xFFF3D6], level: Level { intro: 1.0, verse: 0.85, build: 0.95, chorus: 1.1, solo: 1.0, outro: 0.8, beat: 0.2 } },
        ],
    ),
    // Cake By The Ocean (DNCE): a beach party at sunset. A striped sun sinks over rolling candy
    // waves, confetti rains and bursts on the beat, and a birthday cake bobs on the sea; in the
    // chorus the sky blushes and the party gets louder.
    song(
        "cakebytheocean",
        "dnce",
        look(0xFFE066, 0xFFE4F2, 0xC5A7B6, 0xFF4FA0, 0x1A0610, 0x1AA89A, [0xFF7A3C, 0xFF4FA0, 0x22E0D0], 0x120808, Air::Clear, Type::Marker),
        &[style(Kind::Tide), style(Kind::Swing), style(Kind::Glide)],
        &[style(Kind::Kaleidoscope)],
        119.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.55 }, colours: [0x9A3A9A, 0xFFA05A], level: Level { intro: 1.0, verse: 1.0, build: 1.2, chorus: 1.4, solo: 1.4, outro: 0.8, beat: 0.0 } },
            Layer { paint: Paint::Sun { at: (-0.58, 0.64), r: 0.26, bands: 6 }, colours: [0xFFE066, 0xFF4FA0], level: WARM },
            Layer { paint: Paint::Ridge { horizon: 1.0, height: 0.5, rough: 0.0, speed: 0.12, rows: 3 }, colours: [0x22E0D0, 0x0A6A8A], level: Level { intro: 1.2, verse: 1.0, build: 1.1, chorus: 1.2, solo: 1.3, outro: 1.0, beat: 0.1 } },
            Layer { paint: Paint::Fall { shape: Shape::Confetti, n: 32, size: 0.025, speed: 0.2, sway: 0.7 }, colours: [0xFF4FA0, 0x22E0D0], level: LIFT },
            Layer { paint: Paint::Burst { shape: Shape::Confetti, at: (0.0, 0.7), n: 18, size: 0.03, every: 2 }, colours: [0xFFE066, 0xFF4FA0], level: PEAKS },
            Layer { paint: Paint::Fall { shape: Shape::Bubble, n: 16, size: 0.02, speed: -0.1, sway: 0.5 }, colours: [0xFFE4F2, 0x22E0D0], level: WARM },
            Layer { paint: Paint::Rings { at: (0.62, 0.68), every: 2, reach: 0.5, width: 0.008 }, colours: [0xFFE066, 0x22E0D0], level: PEAKS },
            Layer { paint: Paint::Motif { art: CAKE, at: (0.62, 0.62), size: 0.36, n: 1, moves: Move::Bob }, colours: [0xFFE066, 0xFF4FA0], level: Level { intro: 1.0, verse: 0.9, build: 1.0, chorus: 1.1, solo: 1.0, outro: 0.8, beat: 0.3 } },
        ],
    ),
    // Love You Like A Love Song (Selena Gomez & The Scene): a love song on repeat. Hearts fall
    // through a purple neon glow over a grid, the music's bars climb the foot of the screen, a
    // neon tube runs round it, and a cassette hangs in the corner turning, played again and again.
    song(
        "loveyoulikealovesong",
        "selenagomez",
        look(0xFF6AE6, 0xF2D4FF, 0xB697CD, 0xB04CFF, 0x10041A, 0x5A1A8A, [0xB04CFF, 0xFF4FB8, 0x4C8CFF], 0x080412, Air::Grain, Type::Bold),
        &[style(Kind::Glide), style(Kind::Echo), style(Kind::Slant)],
        &[style(Kind::Ribbons)],
        117.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x1A0A3A, 0x5A1A7A], level: WARM },
            Layer { paint: Paint::Grid { horizon: 0.25, speed: 0.4, cells: 14 }, colours: [0xB04CFF, 0xFF4FB8], level: LIFT },
            Layer { paint: Paint::Tunnel { at: (0.0, 0.0), n: 10, sides: 0, twist: 0.0, speed: 0.25 }, colours: [0x7A2CD0, 0xFF4FB8], level: Level { intro: 0.4, verse: 0.0, build: 0.3, chorus: 0.5, solo: 0.8, outro: 0.2, beat: 0.3 } },
            Layer { paint: Paint::Bars { n: 24, edge: Edge::Bottom, height: 0.28, both: false }, colours: [0xFF4FB8, 0xB04CFF], level: WARM },
            Layer { paint: Paint::Fall { shape: Shape::Heart, n: 28, size: 0.04, speed: 0.15, sway: 0.6 }, colours: [0xFF6AE6, 0xFF9AC8], level: WARM },
            Layer { paint: Paint::Burst { shape: Shape::Heart, at: (0.0, 0.8), n: 20, size: 0.04, every: 4 }, colours: [0xFF4FB8, 0xFFFFFF], level: PEAKS },
            Layer { paint: Paint::Motif { art: TAPE, at: (-0.68, -0.58), size: 0.3, n: 1, moves: Move::Sway }, colours: [0xFF6AE6, 0xB04CFF], level: Level { intro: 1.0, verse: 0.85, build: 0.95, chorus: 1.05, solo: 1.0, outro: 0.8, beat: 0.2 } },
        ],
    ),
];

/// A gem, a spark of glitter at its shoulder.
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

/// A padlock with a ring of light round its body.
const LOCK: &[Mark] = &[
    Mark::Glyph { text: "\u{1F512}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.2), r: 0.9, width: 0.03, ink: Ink::Second },
];

/// A birthday cake.
const CAKE: &[Mark] = &[Mark::Glyph { text: "\u{1F382}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// A cassette with its two reels ringed.
const TAPE: &[Mark] = &[
    Mark::Glyph { text: "\u{1F4FC}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.04, ink: Ink::Second },
];
