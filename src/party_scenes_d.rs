//! Songs of Sir's Focus playlist drawn by the scene kit, group D (`party_scenes`).

use super::*;

pub(super) const SONGS: [Song; 6] = [
    // Lying from You (Linkin Park): a shattered mirror in the dark. Shards of glass fall through cold
    // blue light, cracks star out from a pair of theatre masks that shake on the beat, and in the
    // chorus red beams cut across and the whole mirror flashes.
    song(
        "lyingfromyou",
        "linkinpark",
        look(0x8EC5FF, 0xA7B4C4, 0x7F8EA2, 0xB9707F, 0xFFF1F1, 0x5E0C14, [0xD01C2A, 0x3C7BC4, 0xB5DBFF], 0x04070C, Air::Grain, Type::Narrow),
        &[style(Kind::Echo), style(Kind::Slant), style(Kind::Elastic)],
        &[style(Kind::Mosaic)],
        160.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x0C2142, 0x2A0A12], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.0, -0.2), n: 16, turn: 0.03 }, colours: [0x3C7BC4, 0x0C2142], level: Level { intro: 0.7, verse: 0.25, build: 0.5, chorus: 0.7, solo: 1.0, outro: 0.5, beat: 0.1 } },
            Layer { paint: Paint::Fall { shape: Shape::Shard, n: 36, size: 0.03, speed: 0.3, sway: 0.3 }, colours: [0xB5DBFF, 0x3C7BC4], level: STEADY },
            Layer { paint: Paint::Beams { n: 5, from: Edge::Top, spread: 1.1, sweep: 0.25 }, colours: [0xD01C2A, 0x7A0F1A], level: Level { intro: 0.0, verse: 0.0, build: 0.4, chorus: 0.9, solo: 1.0, outro: 0.0, beat: 0.4 } },
            Layer { paint: Paint::Scan { gap: 0.02, glitch: 0.3 }, colours: [0x3C7BC4, 0xD01C2A], level: Level { intro: 0.3, verse: 0.2, build: 0.4, chorus: 0.5, solo: 0.6, outro: 0.2, beat: 0.3 } },
            Layer { paint: Paint::Burst { shape: Shape::Shard, at: (0.0, -0.45), n: 14, size: 0.035, every: 2 }, colours: [0xFFFFFF, 0xD01C2A], level: PEAKS },
            Layer { paint: Paint::Rings { at: (0.0, -0.45), every: 2, reach: 1.2, width: 0.006 }, colours: [0xD01C2A, 0x8EC5FF], level: PEAKS },
            Layer { paint: Paint::Motif { art: MASKS, at: (0.0, -0.5), size: 0.32, n: 1, moves: Move::Shake }, colours: [0xB5DBFF, 0xD01C2A], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.2 } },
            Layer { paint: Paint::Flash, colours: [0xD01C2A, 0xD01C2A], level: PEAKS },
        ],
    ),
    // What I've Done (Linkin Park): the earth seen from orbit, scarred. A globe turns slowly under
    // red warning glows, smoke columns of embers rise from the ridge below, and when the song ends a
    // sunrise of amber comes up behind it.
    song(
        "whativedone",
        "linkinpark",
        look(0xFF7A4D, 0xE0B8A6, 0xAD8983, 0xCC7669, 0x5A1410, 0x5A1410, [0xFF4A2E, 0xB3261E, 0xFFB45C], 0x080406, Air::Haze, Type::Bold),
        &[style(Kind::Glide), style(Kind::Typeset), style(Kind::Prism)],
        &[style(Kind::Orbit)],
        120.0,
        &[
            Layer { paint: Paint::Stars { n: 120, drift: 0.003, warp: 0.0 }, colours: [0xFFFFFF, 0xFFB45C], level: STEADY },
            Layer { paint: Paint::Sky { horizon: 0.95 }, colours: [0x2A0A0E, 0x3A1A12], level: Level { intro: 0.2, verse: 0.3, build: 0.4, chorus: 0.6, solo: 0.5, outro: 1.0, beat: 0.0 } },
            Layer { paint: Paint::Sun { at: (0.0, 0.55), r: 0.55, bands: 0 }, colours: [0xFFC470, 0xFF6A2E], level: Level { intro: 0.0, verse: 0.0, build: 0.0, chorus: 0.0, solo: 0.2, outro: 1.2, beat: 0.0 } },
            Layer { paint: Paint::Rays { at: (0.0, -0.4), n: 10, turn: 0.015 }, colours: [0xB3261E, 0x2A0A0E], level: PEAKS },
            Layer { paint: Paint::Ridge { horizon: 0.95, height: 0.3, rough: 0.8, speed: 0.01, rows: 3 }, colours: [0x1A0A0C, 0xB3261E], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Ember, n: 40, size: 0.02, speed: -0.12, sway: 0.5 }, colours: [0xFF7A4D, 0xB3261E], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.7, size: 0.35, speed: 0.03 }, colours: [0x3A1A18, 0x80281C], level: STEADY },
            Layer { paint: Paint::Rings { at: (0.0, -0.4), every: 4, reach: 1.1, width: 0.008 }, colours: [0xFF4A2E, 0xFFB45C], level: PEAKS },
            Layer { paint: Paint::Motif { art: GLOBE, at: (0.0, -0.45), size: 0.3, n: 1, moves: Move::Spin }, colours: [0x6FA8DC, 0xFF4A2E], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9, beat: 0.1 } },
        ],
    ),
    // Figure.09 (Linkin Park): a broken screen of cold green light. Scan lines roll down it and on
    // the kicks blocks tear sideways, pixels of code rain through, a grid runs under it all, and a
    // robot face flickers in the corner of the glass until the picture dies away.
    song(
        "figure09",
        "linkinpark",
        look(0x4DFF9C, 0xA6D9BE, 0x78A48D, 0x0F8F54, 0x02140B, 0x0A4A2A, [0x4DFF9C, 0x0F8F54, 0xB8FFD8], 0x020A06, Air::Edge, Type::Narrow),
        &[style(Kind::Script), style(Kind::Typeset), style(Kind::Ticker)],
        &[style(Kind::Equaliser)],
        98.0,
        &[
            Layer { paint: Paint::Grid { horizon: 0.0, speed: 0.4, cells: 16 }, colours: [0x0F8F54, 0x04281A], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Pixel, n: 40, size: 0.018, speed: 0.45, sway: 0.0 }, colours: [0x4DFF9C, 0x0F8F54], level: STEADY },
            Layer { paint: Paint::Stripes { n: 6, angle: 0.0, speed: 0.15 }, colours: [0x0F8F54, 0x04281A], level: PEAKS },
            Layer { paint: Paint::Bars { n: 16, edge: Edge::Bottom, height: 0.4, both: false }, colours: [0x0F8F54, 0x4DFF9C], level: PEAKS },
            Layer { paint: Paint::Rings { at: (0.0, -0.4), every: 2, reach: 1.1, width: 0.005 }, colours: [0x4DFF9C, 0x0F8F54], level: PEAKS },
            Layer { paint: Paint::Scan { gap: 0.014, glitch: 0.6 }, colours: [0x4DFF9C, 0x0F8F54], level: Level { intro: 1.0, verse: 0.6, build: 0.8, chorus: 1.2, solo: 1.0, outro: 0.8, beat: 0.5 } },
            Layer { paint: Paint::Motif { art: ROBOT, at: (0.0, -0.5), size: 0.3, n: 1, moves: Move::Shake }, colours: [0x4DFF9C, 0xB8FFD8], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.7, beat: 0.1 } },
            Layer { paint: Paint::Frame { rim: Rim::Ticks, inset: 0.03 }, colours: [0x4DFF9C, 0x0F8F54], level: STEADY },
        ],
    ),
    // Toxicity (System Of A Down): a city choking at night. A skyline of flickering windows under a
    // sickly sky, acid fog rolling through the streets, ash and spores falling, and a radiation sign
    // that turns slowly above it all; in the chorus the fog rises and the sign blazes.
    song(
        "toxicity",
        "systemofadown",
        look(0xB6FF3C, 0xC9D6A0, 0x98A375, 0x5A8A12, 0x0A1004, 0x2E4A06, [0xB6FF3C, 0x5A8A12, 0xE8FF9A], 0x050802, Air::Haze, Type::Heavy),
        &[style(Kind::Hinge), style(Kind::Scatter), style(Kind::Portal)],
        &[style(Kind::Rush)],
        79.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x0C1A04, 0x3A5A0A], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.66, -0.58), r: 0.2, bands: 0 }, colours: [0x9ACD32, 0x3A5A0A], level: Level { intro: 0.4, verse: 0.2, build: 0.4, chorus: 0.6, solo: 0.8, outro: 0.3, beat: 0.1 } },
            Layer { paint: Paint::Skyline { horizon: 0.85, height: 0.5, seed: 4 }, colours: [0x0A1004, 0xE8FF70], level: Level { intro: 1.0, verse: 1.0, build: 1.0, chorus: 1.2, solo: 1.0, outro: 1.0, beat: 0.4 } },
            Layer { paint: Paint::Fog { n: 8, y: 0.6, size: 0.4, speed: 0.06 }, colours: [0x3A5A0A, 0x9ACD32], level: Level { intro: 0.7, verse: 0.7, build: 0.9, chorus: 1.2, solo: 1.0, outro: 0.8, beat: 0.1 } },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 50, size: 0.012, speed: 0.1, sway: 0.7 }, colours: [0xC9D6A0, 0x66704A], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.0, -0.5), n: 3, turn: 0.2 }, colours: [0xB6FF3C, 0x3A5A0A], level: PEAKS },
            Layer { paint: Paint::Rings { at: (0.0, -0.5), every: 2, reach: 1.2, width: 0.01 }, colours: [0xB6FF3C, 0x5A8A12], level: PEAKS },
            Layer { paint: Paint::Motif { art: RADIATION, at: (0.0, -0.5), size: 0.3, n: 1, moves: Move::Spin }, colours: [0xB6FF3C, 0x2E4A06], level: Level { intro: 1.0, verse: 0.7, build: 0.9, chorus: 1.2, solo: 1.0, outro: 0.8, beat: 0.1 } },
        ],
    ),
    // For Whom The Bell Tolls (Metallica): a battlefield hill under a storm-dark sky. Ash drifts
    // down, rain slants through the smoke, and distant cannon flash on the horizon with the drums;
    // a pair of crossed swords stands planted on the hill and swells in the marching chorus.
    song(
        "forwhomthebelltolls",
        "metallica",
        look(0xE6E0D8, 0xA8A39C, 0x837F79, 0x9C6662, 0xF2EEE8, 0x3A0A0A, [0x8E1B1B, 0x6A7078, 0xFF8A3C], 0x070707, Air::Grain, Type::Heavy),
        &[style(Kind::Glide), style(Kind::Slant), style(Kind::Prism)],
        &[style(Kind::Blocks)],
        114.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.75 }, colours: [0x1A1D24, 0x7A1A14], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.2, size: 0.4, speed: 0.03 }, colours: [0x2A2C32, 0x4A1212], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.78, height: 0.3, rough: 0.35, speed: 0.01, rows: 3 }, colours: [0x4A4D55, 0x050505], level: STEADY },
            Layer { paint: Paint::Burst { shape: Shape::Ember, at: (0.55, 0.45), n: 14, size: 0.05, every: 4 }, colours: [0xFFB060, 0xFF4A1A], level: Level { intro: 0.5, verse: 0.8, build: 1.0, chorus: 1.0, solo: 1.0, outro: 0.3, beat: 0.4 } },
            Layer { paint: Paint::Rain { n: 100, slant: 0.3, speed: 0.8 }, colours: [0xA0A8B4, 0x4A4E56], level: Level { intro: 0.4, verse: 0.5, build: 0.6, chorus: 0.7, solo: 0.8, outro: 0.5, beat: 0.0 } },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 60, size: 0.012, speed: 0.07, sway: 0.8 }, colours: [0x9A958E, 0x4A4642], level: STEADY },
            Layer { paint: Paint::Rings { at: (0.0, 0.62), every: 4, reach: 1.1, width: 0.008 }, colours: [0x8E1B1B, 0xFF8A3C], level: PEAKS },
            Layer { paint: Paint::Motif { art: SWORDS, at: (0.0, 0.62), size: 0.22, n: 1, moves: Move::Pulse }, colours: [0xD8D4CC, 0x8E1B1B], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9, beat: 0.2 } },
            Layer { paint: Paint::Flash, colours: [0x8E1B1B, 0x8E1B1B], level: PEAKS },
        ],
    ),
    // Can You Feel My Heart (Bring Me The Horizon): a cold dark void. An anatomical heart beats in
    // it with rings spreading on every beat, a monitor's trace runs along the bottom, and drops fall
    // slowly through ice-blue light that turns arterial red in the chorus.
    song(
        "canyoufeelmyheart",
        "bringmethehorizon",
        look(0xFF4A5E, 0xBCD4EA, 0x8BA2B9, 0xC07E94, 0x5E0A18, 0x5E0A18, [0xC4152A, 0x2F8FD8, 0xBFE6FF], 0x03060C, Air::Clear, Type::Wide),
        &[style(Kind::Glide), style(Kind::Storyboard), style(Kind::Iris)],
        &[style(Kind::Echo)],
        64.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.95 }, colours: [0x0A2036, 0x2A0610], level: STEADY },
            Layer { paint: Paint::Stars { n: 70, drift: 0.002, warp: 0.0 }, colours: [0xBFE6FF, 0x2F8FD8], level: Level { intro: 0.9, verse: 0.6, build: 0.5, chorus: 0.3, solo: 0.8, outro: 0.9, beat: 0.0 } },
            Layer { paint: Paint::Fog { n: 6, y: 0.0, size: 0.4, speed: 0.03 }, colours: [0x2F8FD8, 0xC4152A], level: Level { intro: 0.6, verse: 0.5, build: 0.8, chorus: 1.0, solo: 0.8, outro: 0.5, beat: 0.2 } },
            Layer { paint: Paint::Fall { shape: Shape::Drop, n: 30, size: 0.025, speed: 0.15, sway: 0.2 }, colours: [0xBFE6FF, 0xC4152A], level: STEADY },
            Layer { paint: Paint::Rings { at: (0.0, -0.4), every: 1, reach: 1.3, width: 0.006 }, colours: [0xC4152A, 0x2F8FD8], level: PEAKS },
            Layer { paint: Paint::Ribbons { n: 1, y: 0.88, waves: 5.0, speed: 0.4 }, colours: [0xFF4A5E, 0xC4152A], level: STEADY },
            Layer { paint: Paint::Motif { art: HEART, at: (0.0, -0.45), size: 0.3, n: 1, moves: Move::Pulse }, colours: [0xC4152A, 0xFF4A5E], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.4 } },
        ],
    ),
];

/// Two theatre masks with a crack of light across them.
const MASKS: &[Mark] = &[
    Mark::Glyph { text: "\u{1F3AD}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Line { pts: &[(-0.2, -0.9), (0.05, -0.2), (-0.1, 0.3), (0.2, 0.9)], width: 0.03, ink: Ink::Second },
];

/// The earth, ringed by a thin line of air.
const GLOBE: &[Mark] = &[
    Mark::Glyph { text: "\u{1F30D}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 1.1, width: 0.03, ink: Ink::Second },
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

/// Crossed swords.
const SWORDS: &[Mark] = &[Mark::Glyph { text: "\u{2694}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// An anatomical heart in a ring of blood.
const HEART: &[Mark] = &[
    Mark::Glyph { text: "\u{1FAC0}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 1.15, width: 0.02, ink: Ink::Second },
];
