//! Songs of Sir's Focus playlist drawn by the scene kit, group B (`party_scenes`).

use super::*;

pub(super) const SONGS: [Song; 6] = [
    // Dirty Deeds Done Dirt Cheap (AC/DC): a film-noir alley in the rain. A skyline of dark towers,
    // wet cobbles catching neon, a street lamp's cone; a telephone rings in its booth's glow, its
    // rings running out on every second beat, and in the chorus the red sign flares.
    song(
        "dirtydeedsdonedirtcheap",
        "acdc",
        look(0x4DF0E0, 0xA9BCCB, 0x7A8C9E, 0xC2789A, 0x6B1030, 0x6B1030, [0xE0245E, 0x2EC4B6, 0xFFC857], 0x04070A, Air::Edge, Type::Narrow),
        &[style(Kind::Storyboard), style(Kind::Script), style(Kind::Glide)],
        &[style(Kind::Poster)],
        135.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.55 }, colours: [0x0A1420, 0x1B3A4A], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.62, height: 0.55, seed: 7 }, colours: [0x101C28, 0xFFC857], level: STEADY },
            Layer { paint: Paint::Beams { n: 2, from: Edge::Top, spread: 0.35, sweep: 0.03 }, colours: [0xFFC857, 0xFFE9A8], level: Level { intro: 0.7, verse: 0.7, build: 0.7, chorus: 0.6, solo: 1.0, outro: 0.5, beat: 0.1 } },
            Layer { paint: Paint::Fog { n: 4, y: 0.7, size: 0.35, speed: 0.03 }, colours: [0x2EC4B6, 0x1B3A4A], level: Level { intro: 0.7, verse: 0.4, build: 0.5, chorus: 0.4, solo: 0.9, outro: 0.8, beat: 0.0 } },
            Layer { paint: Paint::Grid { horizon: 0.62, speed: 0.25, cells: 10 }, colours: [0xE0245E, 0x2EC4B6], level: Level { intro: 0.5, verse: 0.3, build: 0.5, chorus: 0.7, solo: 0.8, outro: 0.4, beat: 0.2 } },
            Layer { paint: Paint::Rain { n: 110, slant: 0.2, speed: 1.4 }, colours: [0xD8F4FF, 0x6FB0C8], level: STEADY },
            Layer { paint: Paint::Rings { at: (0.62, 0.66), every: 2, reach: 0.9, width: 0.006 }, colours: [0xFFC857, 0xE0245E], level: PEAKS },
            Layer { paint: Paint::Motif { art: PHONE, at: (0.62, 0.66), size: 0.3, n: 1, moves: Move::Shake }, colours: [0xFFC857, 0xE0245E], level: Level { intro: 1.0, verse: 0.7, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.7, beat: 0.3 } },
            Layer { paint: Paint::Frame { rim: Rim::Neon, inset: 0.03 }, colours: [0xE0245E, 0x2EC4B6], level: Level { intro: 0.2, verse: 0.1, build: 0.4, chorus: 1.0, solo: 0.8, outro: 0.2, beat: 0.3 } },
        ],
    ),
    // It's a Long Way to the Top (AC/DC): dusk on a mountain. Ridges climb in the dark, a winding
    // road of light switchbacks up them to a crown of light on the summit whose rays turn; in the
    // bagpipe breaks a highland mist rolls through the glen, and the stars come out.
    song(
        "itsalongwaytothetop",
        "acdc",
        look(0xFF9E5E, 0xE8D5F2, 0xAB98BE, 0xB792DB, 0x4B1E6B, 0x4B1E6B, [0xFF7B54, 0xB05CFF, 0xFFC24D], 0x07040C, Air::Haze, Type::Bold),
        &[style(Kind::Glide), style(Kind::Iris), style(Kind::Hinge)],
        &[style(Kind::Flex)],
        136.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x1E0B3A, 0xFF7B54], level: STEADY },
            Layer { paint: Paint::Stars { n: 70, drift: 0.003, warp: 0.0 }, colours: [0xFFFFFF, 0xD7B8FF], level: Level { intro: 0.8, verse: 0.4, build: 0.4, chorus: 0.3, solo: 1.0, outro: 0.9, beat: 0.0 } },
            Layer { paint: Paint::Rays { at: (0.0, -0.55), n: 8, turn: 0.15 }, colours: [0xFFC24D, 0xFF7B54], level: Level { intro: 0.4, verse: 0.2, build: 0.6, chorus: 1.0, solo: 0.8, outro: 0.5, beat: 0.2 } },
            Layer { paint: Paint::Ridge { horizon: 0.55, height: 0.55, rough: 0.6, speed: 0.01, rows: 2 }, colours: [0x3A1A5A, 0x0C0614], level: STEADY },
            Layer { paint: Paint::Ribbons { n: 2, y: 0.55, waves: 3.0, speed: 0.08 }, colours: [0xFFC24D, 0xFF7B54], level: Level { intro: 0.5, verse: 0.4, build: 0.6, chorus: 0.8, solo: 0.7, outro: 0.4, beat: 0.1 } },
            Layer { paint: Paint::Fog { n: 8, y: 0.6, size: 0.4, speed: 0.06 }, colours: [0xE0D0FF, 0x8A6AB0], level: Level { intro: 0.3, verse: 0.15, build: 0.2, chorus: 0.1, solo: 1.5, outro: 0.7, beat: 0.0 } },
            Layer { paint: Paint::Burst { shape: Shape::Star, at: (0.0, -0.55), n: 14, size: 0.02, every: 4 }, colours: [0xFFC24D, 0xFFF4E8], level: PEAKS },
            Layer { paint: Paint::Motif { art: CROWN, at: (0.0, -0.55), size: 0.28, n: 1, moves: Move::Pulse }, colours: [0xFFC24D, 0xFF7B54], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9, beat: 0.2 } },
        ],
    ),
    // Shoot to Thrill (AC/DC): a fairground shooting gallery at night. A bulb-lit marquee, rows of
    // tin targets marching across in step, muzzle flashes and ricochet sparks; the bullseye is hit
    // on the snare, and the chorus is all flash.
    song(
        "shoottothrill",
        "acdc",
        look(0xFFE94D, 0xFFE3B0, 0xB59F85, 0xE63946, 0xFFF8E8, 0x7A1020, [0xE63946, 0xFFE94D, 0x3DDCFF], 0x0A0305, Air::Edge, Type::Sign),
        &[style(Kind::Mosaic), style(Kind::Portal), style(Kind::Scatter)],
        &[style(Kind::Recoil)],
        141.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.5 }, colours: [0x2A0A18, 0x7A1A2E], level: STEADY },
            Layer { paint: Paint::Stripes { n: 6, angle: 0.0, speed: 0.02 }, colours: [0xA01530, 0x1A0610], level: Level { intro: 0.5, verse: 0.25, build: 0.6, chorus: 1.2, solo: 0.8, outro: 0.4, beat: 0.2 } },
            Layer { paint: Paint::Frame { rim: Rim::Bulbs, inset: 0.04 }, colours: [0xFFE94D, 0xE63946], level: STEADY },
            Layer { paint: Paint::Motif { art: TARGET_ROW, at: (0.0, 0.75), size: 0.2, n: 5, moves: Move::March }, colours: [0x9AA3B0, 0xE63946], level: Level { intro: 0.9, verse: 0.7, build: 0.8, chorus: 0.6, solo: 0.9, outro: 0.7, beat: 0.1 } },
            Layer { paint: Paint::Burst { shape: Shape::Spark, at: (-0.8, 0.9), n: 10, size: 0.03, every: 2 }, colours: [0xFFE94D, 0xFFFFFF], level: PEAKS },
            Layer { paint: Paint::Burst { shape: Shape::Spark, at: (0.8, 0.9), n: 10, size: 0.03, every: 2 }, colours: [0x3DDCFF, 0xFFFFFF], level: PEAKS },
            Layer { paint: Paint::Beams { n: 3, from: Edge::Top, spread: 1.2, sweep: 0.2 }, colours: [0xFFE94D, 0xFFF8E8], level: Level { intro: 0.2, verse: 0.1, build: 0.5, chorus: 1.0, solo: 0.9, outro: 0.2, beat: 0.3 } },
            Layer { paint: Paint::Rings { at: (0.62, -0.4), every: 2, reach: 0.7, width: 0.012 }, colours: [0xE63946, 0xFFE94D], level: PEAKS },
            Layer { paint: Paint::Motif { art: BULLSEYE, at: (0.62, -0.4), size: 0.3, n: 1, moves: Move::Pulse }, colours: [0xE63946, 0xFFFFFF], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.3 } },
            Layer { paint: Paint::Flash, colours: [0xFFE94D, 0xFFE94D], level: PEAKS },
        ],
    ),
    // Rock N Roll Train (AC/DC): a steam locomotive thunders through the night. Sleepers rush
    // beneath it along a grid of rails, smoke rolls back, sparks fly off the wheels and lamps pass,
    // while the engine chugs on the beat; in the chorus the stars streak by.
    song(
        "rocknrolltrain",
        "acdc",
        look(0xBFE3FF, 0xD9E4EE, 0x98A6B4, 0xFF7A1A, 0x1A0E04, 0x5A2A08, [0xFF7A1A, 0x3D7BFF, 0xFFD39A], 0x04070C, Air::Grain, Type::Heavy),
        &[style(Kind::Slant), style(Kind::Echo), style(Kind::Hinge)],
        &[style(Kind::Rush)],
        119.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x050A18, 0x14264A], level: STEADY },
            Layer { paint: Paint::Stars { n: 80, drift: 0.05, warp: 0.5 }, colours: [0xFFFFFF, 0x9FC4FF], level: Level { intro: 0.6, verse: 0.5, build: 0.8, chorus: 1.2, solo: 1.0, outro: 0.5, beat: 0.0 } },
            Layer { paint: Paint::Ridge { horizon: 0.6, height: 0.18, rough: 0.5, speed: 0.04, rows: 2 }, colours: [0x16243C, 0x050A12], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.6, speed: 1.6, cells: 2 }, colours: [0xFFA040, 0x6FA0FF], level: Level { intro: 1.0, verse: 0.9, build: 1.0, chorus: 1.4, solo: 1.3, outro: 0.5, beat: 0.2 } },
            Layer { paint: Paint::Fog { n: 6, y: 0.45, size: 0.45, speed: 0.35 }, colours: [0xE8EEF8, 0x6A7A98], level: Level { intro: 1.5, verse: 1.1, build: 1.2, chorus: 1.4, solo: 1.0, outro: 0.8, beat: 0.1 } },
            Layer { paint: Paint::Fall { shape: Shape::Ember, n: 30, size: 0.012, speed: -0.5, sway: 0.5 }, colours: [0xFF7A1A, 0xFFD39A], level: PEAKS },
            Layer { paint: Paint::Burst { shape: Shape::Spark, at: (0.3, 0.88), n: 12, size: 0.025, every: 1 }, colours: [0xFFD39A, 0xFF7A1A], level: PEAKS },
            Layer { paint: Paint::Motif { art: TRAIN, at: (0.0, 0.66), size: 0.42, n: 1, moves: Move::Bob }, colours: [0xFF7A1A, 0xFFD39A], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.3 } },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 3, size: 0.02, speed: 0.3, sway: 0.0 }, colours: [0xFF3B30, 0x3DFF7A], level: Level { intro: 0.8, verse: 0.4, build: 0.4, chorus: 0.4, solo: 0.8, outro: 0.6, beat: 0.0 } },
        ],
    ),
    // Juke Box Hero (Foreigner): a glowing 1950s jukebox fills the night. Arcs of bubbling neon
    // tubes frame it, records turn on its front, and beyond it a stadium's lights come up where the
    // dream leads: the chorus lifts the beams and the crowd.
    song(
        "jukeboxhero",
        "foreigner",
        look(0xFF6EC7, 0xFFD9F0, 0xB592B5, 0x00B3A4, 0x04120F, 0x5A1E55, [0xFF6EC7, 0x00E5D0, 0xFFD23F], 0x070410, Air::Haze, Type::Retro),
        &[style(Kind::Elastic), style(Kind::Portal), style(Kind::Echo)],
        &[style(Kind::Equaliser)],
        177.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.6 }, colours: [0x120824, 0x3A0F40], level: STEADY },
            Layer { paint: Paint::Beams { n: 5, from: Edge::Bottom, spread: 1.4, sweep: 0.1 }, colours: [0xFFD9F0, 0x00E5D0], level: Level { intro: 0.2, verse: 0.15, build: 0.5, chorus: 1.0, solo: 0.9, outro: 0.4, beat: 0.3 } },
            Layer { paint: Paint::Crowd { n: 24, height: 0.14 }, colours: [0x1A0A24, 0xFF6EC7], level: Level { intro: 0.0, verse: 0.3, build: 0.7, chorus: 1.0, solo: 1.0, outro: 0.5, beat: 0.4 } },
            Layer { paint: Paint::Tunnel { at: (0.0, 0.0), n: 7, sides: 0, twist: 0.0, speed: 0.15 }, colours: [0x00E5D0, 0xFF6EC7], level: Level { intro: 0.6, verse: 0.3, build: 0.5, chorus: 0.7, solo: 0.9, outro: 0.5, beat: 0.2 } },
            Layer { paint: Paint::Fall { shape: Shape::Bubble, n: 36, size: 0.02, speed: -0.25, sway: 0.5 }, colours: [0xFFD9F0, 0x00E5D0], level: STEADY },
            Layer { paint: Paint::Rings { at: (0.0, 0.0), every: 2, reach: 1.2, width: 0.008 }, colours: [0xFF6EC7, 0xFFD23F], level: PEAKS },
            Layer { paint: Paint::Motif { art: JUKEBOX, at: (0.62, -0.4), size: 0.55, n: 1, moves: Move::Sway }, colours: [0xFF6EC7, 0xFFD23F], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9, beat: 0.2 } },
            Layer { paint: Paint::Frame { rim: Rim::Neon, inset: 0.03 }, colours: [0x00E5D0, 0xFF6EC7], level: STEADY },
        ],
    ),
    // Detroit Rock City (KISS): Motor City at night. Factory chimneys and a skyline under the
    // smog, headlights and tail lights streaking down a freeway, and a car radio blaring its dial;
    // on the beat its sound rings out, and in the chorus the lights fly past in a rush.
    song(
        "detroitrockcity",
        "kiss",
        look(0xFF3B3B, 0xF2F5FF, 0xA6ABB8, 0xFFFFFF, 0x10131A, 0x7A1414, [0xFF3B3B, 0xFFE9A8, 0x3D7BFF], 0x06070B, Air::Edge, Type::Wide),
        &[style(Kind::Rush), style(Kind::Hinge), style(Kind::Prism)],
        &[style(Kind::Slant)],
        181.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.55 }, colours: [0x0C1020, 0x8A3A20], level: STEADY },
            Layer { paint: Paint::Skyline { horizon: 0.58, height: 0.5, seed: 3 }, colours: [0x141A2A, 0xFFE9A8], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.4, size: 0.35, speed: 0.04 }, colours: [0x7A5040, 0x2A2028], level: Level { intro: 0.7, verse: 0.5, build: 0.5, chorus: 0.4, solo: 0.9, outro: 0.8, beat: 0.0 } },
            Layer { paint: Paint::Grid { horizon: 0.58, speed: 0.9, cells: 4 }, colours: [0xFFE9A8, 0xFF3B3B], level: STEADY },
            Layer { paint: Paint::Stars { n: 45, drift: 0.4, warp: 0.9 }, colours: [0xFFFFFF, 0xFF3B3B], level: Level { intro: 0.4, verse: 0.15, build: 0.4, chorus: 0.8, solo: 0.7, outro: 0.3, beat: 0.0 } },
            Layer { paint: Paint::Beams { n: 2, from: Edge::Bottom, spread: 0.6, sweep: 0.05 }, colours: [0xFFF2C8, 0xFFE9A8], level: Level { intro: 0.5, verse: 0.4, build: 0.6, chorus: 1.2, solo: 0.8, outro: 0.2, beat: 0.2 } },
            Layer { paint: Paint::Bars { n: 18, edge: Edge::Bottom, height: 0.2, both: false }, colours: [0xFF3B3B, 0xFFE9A8], level: PEAKS },
            Layer { paint: Paint::Rings { at: (-0.62, -0.4), every: 1, reach: 0.8, width: 0.008 }, colours: [0xFFE9A8, 0xFF3B3B], level: PEAKS },
            Layer { paint: Paint::Motif { art: RADIO, at: (-0.62, -0.4), size: 0.3, n: 1, moves: Move::Bob }, colours: [0xFF3B3B, 0xFFE9A8], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.8, beat: 0.3 } },
            Layer { paint: Paint::Flash, colours: [0xFF3B3B, 0xFF3B3B], level: PEAKS },
        ],
    ),
];

/// A telephone receiver with a glow ring about it.
const PHONE: &[Mark] = &[
    Mark::Ring { at: (0.0, 0.0), r: 1.1, width: 0.06, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F4DE}", at: (0.0, 0.0), size: 1.6, turn: 0.0, ink: Ink::Main },
];

/// A crown, a light under it.
const CROWN: &[Mark] = &[
    Mark::Oval { at: (0.0, 0.1), r: (1.0, 0.8), turn: 0.0, ink: Ink::Second },
    Mark::Glyph { text: "\u{1F451}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
];

/// A target of the gallery: a bullseye on a ring.
const BULLSEYE: &[Mark] = &[
    Mark::Glyph { text: "\u{1F3AF}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 1.1, width: 0.05, ink: Ink::Light },
];

/// A tin target in a row: a disc on a post.
const TARGET_ROW: &[Mark] = &[
    Mark::Line { pts: &[(0.0, 0.3), (0.0, 1.0)], width: 0.12, ink: Ink::Main },
    Mark::Oval { at: (0.0, -0.4), r: (0.7, 0.7), turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, -0.4), r: 0.4, width: 0.12, ink: Ink::Second },
    Mark::Oval { at: (0.0, -0.4), r: (0.12, 0.12), turn: 0.0, ink: Ink::Second },
];

/// A steam locomotive, its lamp beaming.
const TRAIN: &[Mark] = &[
    Mark::Oval { at: (0.9, 0.0), r: (0.35, 0.35), turn: 0.0, ink: Ink::Light },
    Mark::Glyph { text: "\u{1F682}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
];

/// A jukebox: the glyph of a guitar over a lit arch.
const JUKEBOX: &[Mark] = &[
    Mark::Line { pts: &[(-0.8, 1.0), (-0.8, -0.2), (-0.5, -0.8), (0.0, -1.0), (0.5, -0.8), (0.8, -0.2), (0.8, 1.0)], width: 0.1, ink: Ink::Second },
    Mark::Ring { at: (0.0, 0.0), r: 0.5, width: 0.08, ink: Ink::Main },
    Mark::Glyph { text: "\u{1F3B8}", at: (0.0, 0.0), size: 1.0, turn: 0.0, ink: Ink::Main },
];

/// A car radio and its dial.
const RADIO: &[Mark] = &[
    Mark::Glyph { text: "\u{1F4FB}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.0), r: 1.15, width: 0.05, ink: Ink::Second },
];
