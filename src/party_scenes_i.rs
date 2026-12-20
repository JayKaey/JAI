//! Songs of Sir's Focus playlist drawn by the scene kit, group I (`party_scenes`).

use super::*;

const QUIET: Level = Level { intro: 0.6, verse: 0.3, build: 0.5, chorus: 0.7, solo: 0.9, outro: 0.4, beat: 0.1 };

pub(super) const SONGS: [Song; 6] = [
    // Chabos wissen, wer der Babo ist, swing version (Marti Fischer): a 1930s swing club. Gold rays
    // fan up from the stage like an art-deco poster, spotlights cross from the ceiling, notes drift
    // and a saxophone hops on every beat; the chorus brings the band's bars up out of the floor.
    song(
        "chaboswissenwerderbaboist",
        "martifischer",
        look(0xFFE3A3, 0xF5E6C8, 0xB2A891, 0x8EB69F, 0x062E2A, 0x062E2A, [0xFF9F1C, 0xFFF1D6, 0x12806F], 0x050807, Air::Grain, Type::Retro),
        &[style(Kind::Slant), style(Kind::Elastic), style(Kind::Echo), style(Kind::Glide)],
        &[style(Kind::Swing)],
        180.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x1C1306, 0x5A3A0A], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.0, 1.0), n: 28, turn: 0.015 }, colours: [0xC9822B, 0x5A3A0A], level: Level { intro: 0.9, verse: 0.35, build: 0.6, chorus: 0.8, solo: 1.0, outro: 0.5, beat: 0.2 } },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Top, spread: 0.9, sweep: 0.18 }, colours: [0xFFF1B0, 0xFFC83D], level: Level { intro: 0.7, verse: 0.3, build: 0.6, chorus: 0.9, solo: 1.0, outro: 0.4, beat: 0.2 } },
            Layer { paint: Paint::Fall { shape: Shape::Note, n: 16, size: 0.035, speed: 0.1, sway: 0.7 }, colours: [0xFFE08A, 0xC9822B], level: QUIET },
            Layer { paint: Paint::Bars { n: 22, edge: Edge::Bottom, height: 0.3, both: false }, colours: [0xFFC83D, 0x8A5A12], level: PEAKS },
            Layer { paint: Paint::Frame { rim: Rim::Ticks, inset: 0.04 }, colours: [0xFFC83D, 0xB8860B], level: STEADY },
            Layer { paint: Paint::Rings { at: (0.62, 0.45), every: 2, reach: 0.6, width: 0.006 }, colours: [0xFFF1B0, 0xC9822B], level: PEAKS },
            Layer { paint: Paint::Motif { art: SAX, at: (0.62, 0.45), size: 0.38, n: 1, moves: Move::Bob }, colours: [0xFFC83D, 0xFFF1B0], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.2 } },
            Layer { paint: Paint::Flash, colours: [0xFFC83D, 0xFFC83D], level: PEAKS },
        ],
    ),
    // Houdini (Eminem): a magician's act. Purple smoke puffs rise, sparks drift up, and a hat floats
    // with a ring of gold about it; on the drops the tunnel opens, rings run out and the screen
    // flashes, as if the whole stage had vanished.
    song(
        "houdini",
        "eminem",
        look(0xFFD36E, 0xE6D8FF, 0xB194E4, 0xAE8CE3, 0x3A1670, 0x3A1670, [0x9B5CFF, 0xFFD36E, 0xFF5CC8], 0x07040E, Air::Haze, Type::Bold),
        &[style(Kind::Portal), style(Kind::Prism), style(Kind::Scatter)],
        &[style(Kind::Stardust)],
        127.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.55 }, colours: [0x1A0838, 0x4A1A8A], level: STEADY },
            Layer { paint: Paint::Tunnel { at: (0.0, 0.0), n: 9, sides: 0, twist: 0.0, speed: 0.4 }, colours: [0xFFD36E, 0x5B2A9E], level: Level { intro: 0.5, verse: 0.0, build: 0.3, chorus: 0.0, solo: 1.0, outro: 0.5, beat: 0.3 } },
            Layer { paint: Paint::Fog { n: 8, y: 0.6, size: 0.35, speed: 0.05 }, colours: [0x7B3FD1, 0xC9A6FF], level: QUIET },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 24, size: 0.025, speed: -0.12, sway: 0.5 }, colours: [0xFFD36E, 0xFFF1C8], level: STEADY },
            Layer { paint: Paint::Rays { at: (-0.62, 0.55), n: 14, turn: 0.05 }, colours: [0xFFD36E, 0x7B3FD1], level: Level { intro: 0.3, verse: 0.0, build: 0.5, chorus: 1.0, solo: 0.6, outro: 0.0, beat: 0.3 } },
            Layer { paint: Paint::Rings { at: (-0.62, 0.55), every: 4, reach: 1.3, width: 0.007 }, colours: [0xFFD36E, 0x9B5CFF], level: PEAKS },
            Layer { paint: Paint::Burst { shape: Shape::Spark, at: (-0.62, 0.55), n: 20, size: 0.03, every: 4 }, colours: [0xFFD36E, 0xFFF1C8], level: PEAKS },
            Layer { paint: Paint::Motif { art: HAT, at: (-0.62, 0.55), size: 0.36, n: 1, moves: Move::Float }, colours: [0xFFD36E, 0x9B5CFF], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9, beat: 0.2 } },
            Layer { paint: Paint::Flash, colours: [0xC9A6FF, 0xC9A6FF], level: PEAKS },
        ],
    ),
    // Fun, Fun, Fun (Pharrell Williams): a cartoon fun-park. A blue and yellow print of dots under
    // slow stripes, confetti and little bananas tumbling down, a row of bananas hopping along the
    // bottom; the chorus fires more confetti from the floor.
    song(
        "funfunfun",
        "pharrellwilliams",
        look(0xFFE600, 0xDDF0FF, 0x86B6F4, 0x87B6F1, 0x0A2A6A, 0x0A2A6A, [0xFFE600, 0x2E9BFF, 0xFF6A3D], 0x050A14, Air::Clear, Type::Marker),
        &[style(Kind::Elastic), style(Kind::Tumble), style(Kind::Blocks)],
        &[style(Kind::Flex)],
        127.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x0A2A6A, 0x1E6FE0], level: Level { intro: 0.8, verse: 0.5, build: 0.6, chorus: 0.8, solo: 1.0, outro: 0.8, beat: 0.0 } },
            Layer { paint: Paint::Stripes { n: 7, angle: 0.35, speed: 0.04 }, colours: [0xFFE600, 0x2E9BFF], level: Level { intro: 0.7, verse: 0.3, build: 0.5, chorus: 0.7, solo: 1.0, outro: 0.7, beat: 0.1 } },
            Layer { paint: Paint::Dots { size: 0.06 }, colours: [0x2E9BFF, 0xFFE600], level: Level { intro: 0.5, verse: 0.2, build: 0.4, chorus: 0.4, solo: 0.8, outro: 0.4, beat: 0.4 } },
            Layer { paint: Paint::Fall { shape: Shape::Confetti, n: 40, size: 0.025, speed: 0.16, sway: 0.7 }, colours: [0xFFE600, 0xFF6A3D], level: Level { intro: 0.9, verse: 0.7, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9, beat: 0.1 } },
            Layer { paint: Paint::Fall { shape: Shape::Glyph("\u{1F34C}"), n: 7, size: 0.05, speed: 0.1, sway: 0.9 }, colours: [0xFFE600, 0xFFE600], level: QUIET },
            Layer { paint: Paint::Burst { shape: Shape::Confetti, at: (0.0, 1.0), n: 30, size: 0.03, every: 2 }, colours: [0xFFE600, 0x2E9BFF], level: PEAKS },
            Layer { paint: Paint::Frame { rim: Rim::Panel, inset: 0.03 }, colours: [0xFFE600, 0x0A2A6A], level: Level { intro: 0.9, verse: 0.6, build: 0.7, chorus: 1.0, solo: 1.0, outro: 0.7, beat: 0.0 } },
            Layer { paint: Paint::Motif { art: BANANA, at: (0.0, 0.78), size: 0.2, n: 4, moves: Move::Dance }, colours: [0xFFE600, 0xFF6A3D], level: Level { intro: 1.0, verse: 0.9, build: 1.0, chorus: 1.0, solo: 1.0, outro: 0.9, beat: 0.3 } },
        ],
    ),
    // Survivor / I Will Survive (Glee Cast): a show-choir stage. A silver spotlight crosses the dark
    // over a dance floor that rushes up in purple, glitter falls, a crowd's hands rise along the
    // bottom and a microphone sways on its stand; in the chorus the lights and the glitter come on.
    song(
        "survivoriwillsurvive",
        "gleecast",
        look(0xE6E6FF, 0xB8B8D0, 0xAA92E8, 0x9C82D4, 0xFFFFFF, 0x3A1A78, [0xB07CFF, 0xE6E6FF, 0xFF5CC8], 0x08060F, Air::Edge, Type::Wide),
        &[style(Kind::Typeset), style(Kind::Glide), style(Kind::Hinge)],
        &[style(Kind::Echo)],
        128.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x120828, 0x3A1A78], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.62, speed: 0.25, cells: 12 }, colours: [0x9B6BFF, 0x3A1A78], level: Level { intro: 0.8, verse: 0.45, build: 0.7, chorus: 0.9, solo: 1.0, outro: 0.5, beat: 0.2 } },
            Layer { paint: Paint::Beams { n: 4, from: Edge::Top, spread: 1.0, sweep: 0.14 }, colours: [0xE6E6FF, 0x9B6BFF], level: Level { intro: 0.6, verse: 0.3, build: 0.6, chorus: 1.0, solo: 1.0, outro: 0.4, beat: 0.3 } },
            Layer { paint: Paint::Rays { at: (0.0, -1.1), n: 14, turn: 0.04 }, colours: [0xB07CFF, 0x3A1A78], level: Level { intro: 0.2, verse: 0.0, build: 0.4, chorus: 1.0, solo: 0.8, outro: 0.0, beat: 0.3 } },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 36, size: 0.02, speed: 0.1, sway: 0.5 }, colours: [0xFFFFFF, 0xB07CFF], level: Level { intro: 0.8, verse: 0.4, build: 0.7, chorus: 1.0, solo: 1.0, outro: 0.5, beat: 0.2 } },
            Layer { paint: Paint::Crowd { n: 14, height: 0.22 }, colours: [0x2A1A4A, 0x7A3FD8], level: STEADY },
            Layer { paint: Paint::Rings { at: (-0.72, -0.5), every: 4, reach: 0.9, width: 0.006 }, colours: [0xE6E6FF, 0xB07CFF], level: PEAKS },
            Layer { paint: Paint::Motif { art: MIC, at: (-0.72, -0.5), size: 0.4, n: 1, moves: Move::Sway }, colours: [0xE6E6FF, 0x9B6BFF], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.2 } },
            Layer { paint: Paint::Flash, colours: [0xB07CFF, 0xB07CFF], level: PEAKS },
        ],
    ),
    // Carnival (John Michael Howell): a night carnival. A marquee of bulbs runs round the screen,
    // a big top's red and cream rays fall from its peak, a ferris wheel turns in lights at the right,
    // and a tent hops on the beat; fireworks go up in the chorus.
    song(
        "carnival",
        "johnmichaelhowell",
        look(0xFFF1D6, 0xE8C8A8, 0xE4776C, 0xE47F72, 0x7A0F18, 0x7A0F18, [0xE0262F, 0xFFF1D6, 0xFFB03D], 0x0C0505, Air::Haze, Type::Sign),
        &[style(Kind::Scatter), style(Kind::Slant), style(Kind::Prism)],
        &[style(Kind::Constellation)],
        131.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x1A0608, 0x5A1018], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.0, -1.1), n: 24, turn: 0.0 }, colours: [0xE0262F, 0xFFF1D6], level: Level { intro: 0.9, verse: 0.3, build: 0.5, chorus: 0.3, solo: 1.0, outro: 0.5, beat: 0.1 } },
            Layer { paint: Paint::Rays { at: (0.68, 0.1), n: 12, turn: 0.1 }, colours: [0xFFB03D, 0xFFF1D6], level: Level { intro: 0.9, verse: 0.4, build: 0.5, chorus: 0.6, solo: 1.0, outro: 0.6, beat: 0.1 } },
            Layer { paint: Paint::Tunnel { at: (0.68, 0.1), n: 2, sides: 0, twist: 0.0, speed: 0.02 }, colours: [0xFFF1D6, 0xFFB03D], level: STEADY },
            Layer { paint: Paint::Burst { shape: Shape::Star, at: (0.0, -0.3), n: 30, size: 0.03, every: 4 }, colours: [0xFFF1D6, 0xE0262F], level: PEAKS },
            Layer { paint: Paint::Crowd { n: 16, height: 0.16 }, colours: [0x2A0A0C, 0xE0262F], level: STEADY },
            Layer { paint: Paint::Motif { art: TENT, at: (-0.66, 0.4), size: 0.4, n: 1, moves: Move::Bob }, colours: [0xE0262F, 0xFFF1D6], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.2 } },
            Layer { paint: Paint::Frame { rim: Rim::Bulbs, inset: 0.035 }, colours: [0xFFF1D6, 0xE0262F], level: Level { intro: 1.0, verse: 0.8, build: 1.0, chorus: 1.2, solo: 1.0, outro: 0.8, beat: 0.5 } },
        ],
    ),
    // The Bidding (Tally Hall): an old auction house. Green felt and sepia dust under one gold lamp,
    // a row of bidders' hands along the bottom and coins drifting; the gavel strikes on every beat
    // and rings run out from where it falls, harder in the chorus.
    song(
        "thebidding",
        "tallyhall",
        look(0xF2C14E, 0xD9C3A0, 0xA2A97F, 0x859470, 0x0F2E1C, 0x0F2E1C, [0xFFB347, 0x1F6B45, 0x8A3B1E], 0x060805, Air::Haze, Type::Serif),
        &[style(Kind::Hinge), style(Kind::Typeset), style(Kind::Scatter)],
        &[style(Kind::Recoil)],
        146.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x0A1A10, 0x1F5A36], level: STEADY },
            Layer { paint: Paint::Dots { size: 0.07 }, colours: [0xB08A5A, 0x2F7A4A], level: Level { intro: 0.5, verse: 0.2, build: 0.3, chorus: 0.3, solo: 0.6, outro: 0.3, beat: 0.1 } },
            Layer { paint: Paint::Beams { n: 2, from: Edge::Top, spread: 0.5, sweep: 0.05 }, colours: [0xF2C14E, 0xB08A5A], level: Level { intro: 0.8, verse: 0.3, build: 0.6, chorus: 1.3, solo: 1.0, outro: 0.5, beat: 0.1 } },
            Layer { paint: Paint::Fog { n: 6, y: 0.3, size: 0.3, speed: 0.03 }, colours: [0x8A6A3A, 0xD9C3A0], level: Level { intro: 0.9, verse: 0.7, build: 0.7, chorus: 0.5, solo: 1.0, outro: 0.6, beat: 0.0 } },
            Layer { paint: Paint::Fall { shape: Shape::Coin, n: 12, size: 0.035, speed: 0.07, sway: 0.6 }, colours: [0xF2C14E, 0xB08A5A], level: QUIET },
            Layer { paint: Paint::Crowd { n: 10, height: 0.2 }, colours: [0x1A1208, 0x8A6A3A], level: STEADY },
            Layer { paint: Paint::Rings { at: (0.68, 0.55), every: 1, reach: 0.8, width: 0.01 }, colours: [0xF2C14E, 0x2F7A4A], level: Level { intro: 0.5, verse: 0.4, build: 0.7, chorus: 1.2, solo: 1.0, outro: 0.4, beat: 0.5 } },
            Layer { paint: Paint::Burst { shape: Shape::Coin, at: (0.68, 0.55), n: 14, size: 0.035, every: 2 }, colours: [0xF2C14E, 0xB08A5A], level: PEAKS },
            Layer { paint: Paint::Motif { art: GAVEL, at: (0.68, 0.55), size: 0.36, n: 1, moves: Move::Bob }, colours: [0xF2C14E, 0xF6E8C8], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.3 } },
            Layer { paint: Paint::Frame { rim: Rim::Ticks, inset: 0.04 }, colours: [0xF2C14E, 0xB08A5A], level: STEADY },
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

/// A gavel and the block it strikes.
const GAVEL: &[Mark] = &[
    Mark::Oval { at: (0.0, 0.85), r: (0.8, 0.14), turn: 0.0, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F528}", at: (0.0, -0.1), size: 1.7, turn: 0.0, ink: Ink::Main },
];
