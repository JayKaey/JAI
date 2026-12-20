//! Songs of Sir's Focus playlist drawn by the scene kit, group H (`party_scenes`).

use super::*;

pub(super) const SONGS: [Song; 6] = [
    // Bombs Away (Shotgun Willy): a cartoon air raid in comic panels. Round black bombs with
    // sputtering fuses drop through red smoke over a ruined skyline; each hit bursts into comic stars
    // and a ring of shock, and the one big bomb bobs in the middle of every break.
    song(
        "bombsaway",
        "shotgunwilly",
        look(0xFF4A3C, 0xFFD2C4, 0xBE877D, 0xED8180, 0x5E0C14, 0x5E0C14, [0xFF3B30, 0xFFC93C, 0x8A1020], 0x0A0304, Air::Grain, Type::Marker),
        &[style(Kind::Slant), style(Kind::Scatter), style(Kind::Echo)],
        &[style(Kind::Recoil)],
        100.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.55 }, colours: [0x3A0A10, 0xC4202A], level: STEADY },
            Layer { paint: Paint::Dots { size: 0.05 }, colours: [0x8A1020, 0xFF3B30], level: Level { intro: 0.4, verse: 0.15, build: 0.3, chorus: 0.4, solo: 0.6, outro: 0.2, beat: 0.5 } },
            Layer { paint: Paint::Skyline { horizon: 0.72, height: 0.3, seed: 7 }, colours: [0x1A0507, 0xFFC93C], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.62, size: 0.32, speed: 0.05 }, colours: [0x6A1A1E, 0xFF7A4A], level: Level { intro: 0.5, verse: 0.4, build: 0.6, chorus: 0.8, solo: 0.9, outro: 0.5, beat: 0.2 } },
            Layer { paint: Paint::Fall { shape: Shape::Glyph("\u{1F4A3}"), n: 9, size: 0.11, speed: 0.55, sway: 0.1 }, colours: [0xFFE3D0, 0xFF3B30], level: Level { intro: 0.7, verse: 0.35, build: 0.7, chorus: 1.0, solo: 1.0, outro: 0.4, beat: 0.1 } },
            Layer { paint: Paint::Rays { at: (0.0, 0.75), n: 12, turn: 0.15 }, colours: [0xFFC93C, 0xFF3B30], level: Level { intro: 0.2, verse: 0.0, build: 0.4, chorus: 0.9, solo: 0.9, outro: 0.1, beat: 0.4 } },
            Layer { paint: Paint::Burst { shape: Shape::Star, at: (0.0, 0.7), n: 14, size: 0.045, every: 4 }, colours: [0xFFC93C, 0xFF3B30], level: PEAKS },
            Layer { paint: Paint::Rings { at: (0.0, 0.7), every: 4, reach: 1.2, width: 0.014 }, colours: [0xFFC93C, 0xFF3B30], level: PEAKS },
            Layer { paint: Paint::Motif { art: BOMB, at: (0.62, -0.5), size: 0.34, n: 1, moves: Move::Bob }, colours: [0xF4E4D6, 0xFFC93C], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.2 } },
            Layer { paint: Paint::Flash, colours: [0xFF3B30, 0xFF3B30], level: PEAKS },
            Layer { paint: Paint::Frame { rim: Rim::Panel, inset: 0.04 }, colours: [0xFFF1DC, 0xFF3B30], level: STEADY },
        ],
    ),
    // Married to the Bag (Shotgun Willy): a vault in green and gold. Banknotes and coins rain down
    // through golden rays, a marquee of bulbs chases round the screen, and a money bag hops in a
    // corner with every beat (in the middle between the words); the chorus pours coins from both sides.
    song(
        "marriedtothebag",
        "shotgunwilly",
        look(0xFFD84A, 0xCFEFC0, 0x8EB588, 0x7FBA85, 0x0F3D1E, 0x0F3D1E, [0x2ECC71, 0xFFD84A, 0x0E5A2A], 0x020A05, Air::Haze, Type::Wide),
        &[style(Kind::Portal), style(Kind::Glide), style(Kind::Typeset)],
        &[style(Kind::Tumble)],
        122.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x0B4A22, 0x1C8C46], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.0, -1.1), n: 14, turn: 0.08 }, colours: [0xFFD84A, 0x2ECC71], level: Level { intro: 0.5, verse: 0.2, build: 0.4, chorus: 0.7, solo: 0.9, outro: 0.3, beat: 0.2 } },
            Layer { paint: Paint::Bars { n: 24, edge: Edge::Bottom, height: 0.3, both: false }, colours: [0xFFD84A, 0x1E7A3C], level: Level { intro: 0.4, verse: 0.3, build: 0.5, chorus: 0.8, solo: 0.9, outro: 0.3, beat: 0.4 } },
            Layer { paint: Paint::Fall { shape: Shape::Bill, n: 22, size: 0.07, speed: 0.22, sway: 0.7 }, colours: [0x5FE08A, 0x1E7A3C], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Coin, n: 26, size: 0.04, speed: 0.4, sway: 0.2 }, colours: [0xFFD84A, 0xC99A1E], level: Level { intro: 0.4, verse: 0.4, build: 0.7, chorus: 1.2, solo: 1.0, outro: 0.4, beat: 0.1 } },
            Layer { paint: Paint::Burst { shape: Shape::Coin, at: (0.0, 0.8), n: 12, size: 0.04, every: 2 }, colours: [0xFFD84A, 0xFFF6C8], level: PEAKS },
            Layer { paint: Paint::Rings { at: (0.0, -0.05), every: 2, reach: 1.0, width: 0.008 }, colours: [0xFFD84A, 0x2ECC71], level: PEAKS },
            Layer { paint: Paint::Motif { art: BAG, at: (-0.62, 0.52), size: 0.36, n: 1, moves: Move::Bob }, colours: [0xFFD84A, 0x2ECC71], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.2 } },
            Layer { paint: Paint::Frame { rim: Rim::Bulbs, inset: 0.03 }, colours: [0xFFD84A, 0x2ECC71], level: PEAKS },
        ],
    ),
    // Warteliste (Waifu Jackson): a waiting room under fluorescent tubes. A corridor of squares
    // recedes behind the words, a clock's hands tick round, a row of waiting heads fills the foot of
    // the screen and tickets file past in a queue; in the chorus the tubes flicker and the clock races.
    song(
        "warteliste",
        "waifujackson",
        look(0xB6F2C8, 0xE6F7EC, 0xA1C1AC, 0x8FD9A8, 0x0A1A10, 0x1E4A33, [0x9FE8B8, 0xE8FFF0, 0x5CBF8A], 0x040A07, Air::Edge, Type::Narrow),
        &[style(Kind::Typeset), style(Kind::Script), style(Kind::Ticker)],
        &[style(Kind::Hinge)],
        124.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x1A3326, 0x0A1A10], level: STEADY },
            Layer { paint: Paint::Tunnel { at: (0.0, 0.0), n: 9, sides: 4, twist: 0.0, speed: 0.12 }, colours: [0x5CBF8A, 0x1E4A33], level: Level { intro: 0.7, verse: 0.4, build: 0.6, chorus: 0.8, solo: 0.9, outro: 0.5, beat: 0.1 } },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Top, spread: 0.5, sweep: 0.02 }, colours: [0xE8FFF0, 0x9FE8B8], level: Level { intro: 0.5, verse: 0.35, build: 0.5, chorus: 0.8, solo: 0.7, outro: 0.4, beat: 0.5 } },
            Layer { paint: Paint::Rays { at: (0.0, -0.05), n: 12, turn: 0.1 }, colours: [0x9FE8B8, 0x5CBF8A], level: Level { intro: 0.4, verse: 0.2, build: 0.5, chorus: 0.7, solo: 0.9, outro: 0.3, beat: 0.2 } },
            Layer { paint: Paint::Rings { at: (0.0, -0.05), every: 1, reach: 0.9, width: 0.005 }, colours: [0xE8FFF0, 0x9FE8B8], level: Level { intro: 0.6, verse: 0.3, build: 0.5, chorus: 0.8, solo: 0.9, outro: 0.5, beat: 0.4 } },
            Layer { paint: Paint::Scan { gap: 0.01, glitch: 0.1 }, colours: [0x9FE8B8, 0x1E4A33], level: STEADY },
            Layer { paint: Paint::Crowd { n: 14, height: 0.2 }, colours: [0x2F7A55, 0x9FE8B8], level: STEADY },
            Layer { paint: Paint::Motif { art: TICKET, at: (0.0, -0.45), size: 0.2, n: 4, moves: Move::March }, colours: [0xB6F2C8, 0xE8FFF0], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.1 } },
            Layer { paint: Paint::Frame { rim: Rim::Ticks, inset: 0.03 }, colours: [0x9FE8B8, 0xE8FFF0], level: STEADY },
        ],
    ),
    // Nutella Ficker (Waifu Jackson): a breakfast party at the kitchen table. Chocolate drips down
    // from the top while a brown lake rolls at the foot, hazelnuts fall, cream confetti bursts on the
    // beat, and a jar with a spoon bobs in a corner (in the middle between the words).
    song(
        "nutellaficker",
        "waifujackson",
        look(0xFFE2B8, 0xD9B38C, 0xAA8361, 0xA87D5B, 0xFFF1DC, 0x3A1D0C, [0xC8742F, 0xFFF1DC, 0x5A2A10], 0x070302, Air::Haze, Type::Retro),
        &[style(Kind::Scatter), style(Kind::Glide), style(Kind::Swing)],
        &[style(Kind::Elastic)],
        140.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x5A3318, 0xD8944E], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.0, -0.05), n: 10, turn: 0.04 }, colours: [0xF0C27B, 0xC8894A], level: Level { intro: 0.6, verse: 0.12, build: 0.4, chorus: 0.7, solo: 0.9, outro: 0.4, beat: 0.2 } },
            Layer { paint: Paint::Fall { shape: Shape::Drop, n: 20, size: 0.05, speed: 0.16, sway: 0.0 }, colours: [0x6B3A1E, 0x3A1D0C], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Glyph("\u{1F330}"), n: 12, size: 0.05, speed: 0.3, sway: 0.4 }, colours: [0xC8894A, 0xFFE2B8], level: Level { intro: 0.6, verse: 0.4, build: 0.6, chorus: 1.0, solo: 0.9, outro: 0.4, beat: 0.1 } },
            Layer { paint: Paint::Burst { shape: Shape::Confetti, at: (0.0, 0.3), n: 16, size: 0.035, every: 2 }, colours: [0xFFE2B8, 0xF0C27B], level: PEAKS },
            Layer { paint: Paint::Ridge { horizon: 0.86, height: 0.16, rough: 0.0, speed: 0.1, rows: 2 }, colours: [0xA0622E, 0x3A1D0C], level: STEADY },
            Layer { paint: Paint::Motif { art: JAR, at: (0.64, 0.52), size: 0.34, n: 1, moves: Move::Bob }, colours: [0xF0B070, 0xFFE2B8], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.2 } },
            Layer { paint: Paint::Frame { rim: Rim::Bulbs, inset: 0.03 }, colours: [0xFFE2B8, 0xC8894A], level: PEAKS },
        ],
    ),
    // Cool & Fresh (Julien Bam, Julia Beautx): an ice-cold summer drink seen through the glass.
    // Bubbles rise in thick columns, mint leaves float, a lemon slice shines in a corner, a liquid
    // line of waves laps the foot, and ice cubes clink in a row on every beat.
    song(
        "coolfresh",
        "julienbam",
        look(0x7DF3FF, 0xD7FBF0, 0x8BBCBB, 0x00B8D9, 0x02161C, 0x07566B, [0x00E5FF, 0xB6FFB0, 0xFFF04D], 0x02080B, Air::Clear, Type::Wide),
        &[style(Kind::Glide), style(Kind::Portal), style(Kind::Echo)],
        &[style(Kind::Tide)],
        120.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x0A6C86, 0x03222C], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.7, -0.5), r: 0.2, bands: 0 }, colours: [0xFFF04D, 0xB6FFB0], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.7, -0.5), n: 10, turn: 0.05 }, colours: [0xFFF04D, 0xB6FFB0], level: Level { intro: 0.6, verse: 0.15, build: 0.4, chorus: 0.7, solo: 0.9, outro: 0.4, beat: 0.2 } },
            Layer { paint: Paint::Fall { shape: Shape::Bubble, n: 70, size: 0.02, speed: -0.2, sway: 0.5 }, colours: [0x9FF7FF, 0x00E5FF], level: Level { intro: 0.8, verse: 0.8, build: 1.0, chorus: 1.4, solo: 1.0, outro: 0.6, beat: 0.1 } },
            Layer { paint: Paint::Fall { shape: Shape::Leaf, n: 8, size: 0.04, speed: 0.08, sway: 0.9 }, colours: [0xB6FFB0, 0x4CC38A], level: Level { intro: 0.7, verse: 0.5, build: 0.6, chorus: 0.9, solo: 0.9, outro: 0.5, beat: 0.0 } },
            Layer { paint: Paint::Burst { shape: Shape::Shard, at: (0.0, 0.1), n: 12, size: 0.035, every: 4 }, colours: [0xD7FBFF, 0x7DF3FF], level: PEAKS },
            Layer { paint: Paint::Ribbons { n: 3, y: 0.85, waves: 2.5, speed: 0.15 }, colours: [0x00E5FF, 0x0A6C86], level: STEADY },
            Layer { paint: Paint::Rings { at: (0.0, 0.0), every: 4, reach: 1.1, width: 0.007 }, colours: [0x7DF3FF, 0xB6FFB0], level: PEAKS },
            Layer { paint: Paint::Motif { art: ICE, at: (0.0, 0.62), size: 0.17, n: 3, moves: Move::Dance }, colours: [0xBDF6FF, 0x00E5FF], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.2 } },
        ],
    ),
    // Tut uns leid (Julien Bam): a comic apology in soft pink. Folded hands float in a corner (in the
    // middle between the words) among speech bubbles that drift up, a white flag waves at the top,
    // petals and hearts fall slowly, and the hills are blushing; the chorus swells into a warm haze.
    song(
        "tutunsleid",
        "julienbam",
        look(0xFFB3C7, 0xFFE0E8, 0xC59BA7, 0xE8799A, 0x1A0A10, 0x5C2A3C, [0xFF9EB8, 0xFFFFFF, 0xFFC2A8], 0x0B0508, Air::Haze, Type::Bold),
        &[style(Kind::Storyboard), style(Kind::Script), style(Kind::Highlighter)],
        &[style(Kind::Swing)],
        110.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x5A1F36, 0xE0708F], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.8, height: 0.16, rough: 0.0, speed: 0.02, rows: 3 }, colours: [0xE8799A, 0x2A0E18], level: STEADY },
            Layer { paint: Paint::Fog { n: 3, y: 0.45, size: 0.3, speed: 0.03 }, colours: [0xFF9EB8, 0xE8799A], level: Level { intro: 0.4, verse: 0.3, build: 0.5, chorus: 0.8, solo: 0.7, outro: 0.4, beat: 0.1 } },
            Layer { paint: Paint::Fall { shape: Shape::Glyph("\u{1F4AC}"), n: 7, size: 0.08, speed: -0.1, sway: 0.5 }, colours: [0xFFE0E8, 0xFFB3C7], level: Level { intro: 0.8, verse: 0.5, build: 0.6, chorus: 0.8, solo: 1.0, outro: 0.5, beat: 0.0 } },
            Layer { paint: Paint::Fall { shape: Shape::Petal, n: 26, size: 0.03, speed: 0.1, sway: 0.8 }, colours: [0xFFB3C7, 0xFFE0E8], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Heart, n: 10, size: 0.025, speed: -0.12, sway: 0.5 }, colours: [0xFF7A9E, 0xFFB3C7], level: Level { intro: 0.4, verse: 0.3, build: 0.6, chorus: 1.0, solo: 0.8, outro: 0.3, beat: 0.2 } },
            Layer { paint: Paint::Ribbons { n: 2, y: -0.75, waves: 2.0, speed: 0.5 }, colours: [0xFFFFFF, 0xFFE0E8], level: Level { intro: 0.9, verse: 0.4, build: 0.5, chorus: 0.7, solo: 0.9, outro: 0.8, beat: 0.2 } },
            Layer { paint: Paint::Rings { at: (0.0, -0.05), every: 4, reach: 1.1, width: 0.006 }, colours: [0xFFB3C7, 0xFFFFFF], level: PEAKS },
            Layer { paint: Paint::Motif { art: HANDS, at: (-0.64, -0.5), size: 0.36, n: 1, moves: Move::Float }, colours: [0xFFE0E8, 0xFFFFFF], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.1 } },
        ],
    ),
];

/// A cartoon bomb with the burst of its blast behind its fuse.
const BOMB: &[Mark] = &[
    Mark::Glyph { text: "\u{1F4A3}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.05, ink: Ink::Second },
];

/// A money bag with a ring of gold about it.
const BAG: &[Mark] = &[
    Mark::Glyph { text: "\u{1F4B0}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 0.95, width: 0.04, ink: Ink::Second },
];

/// A waiting number: a ticket.
const TICKET: &[Mark] = &[Mark::Glyph { text: "\u{1F3AB}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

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
