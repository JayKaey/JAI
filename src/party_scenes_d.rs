//! Songs of Sir's Focus playlist drawn by the scene kit, group D (`party_scenes`).

use super::*;

pub(super) const SONGS: [Song; 5] = [
    // Fractured shafts of cold and crimson light behind falling glass.
    song(
        "lyingfromyou",
        "linkinpark",
        look(0x8EC5FF, 0xA7B4C4, 0x7F8EA2, 0xB9707F, 0xFFF1F1, 0x5E0C14, [0xD01C2A, 0x3C7BC4, 0xB5DBFF], 0x04070C, Air::Grain, Type::Narrow),
        &[style(Kind::Echo), style(Kind::Hinge)],
        &[style(Kind::Recoil), style(Kind::Flex)],
        Stage::Whole,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x0A1830, 0x1B3A5C], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, 0.1), r: 0.9 }, colours: [0x3C7BC4, 0x0A1830], level: STEADY },
            Layer { paint: Paint::Stripes { n: 5, angle: 0.65, speed: 0.009 }, colours: [0x467CA3, 0x51132D], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Shard, n: 10, size: 0.026, speed: 0.04, sway: 0.2 }, colours: [0xB5DBFF, 0x3C7BC4], level: STEADY },
            Layer { paint: Paint::Beams { n: 2, from: Edge::Top, spread: 0.4, sweep: 0.03 }, colours: [0xD01C2A, 0x5E0C14], level: LATE },
            Layer { paint: Paint::Fog { n: 4, y: 0.75, size: 0.4, speed: 0.03 }, colours: [0x3C7BC4, 0x0A1830], level: BARE },
            Layer { paint: Paint::Rays { at: (0.8, -0.78), n: 7, turn: -0.019 }, colours: [0xA3D6F1, 0xC91428], level: PEAKS },
            layer(Paint::Set(Scenery::Facets), 0x4EAEFF, 0xFF384D, ALWAYS),
            Layer { paint: Paint::Vignette { reach: 0.35 }, colours: [0x0A1830, 0x000000], level: STEADY },
        ],
    ),
    // A green monitor resolves into a city above a perspective grid.
    song(
        "figure09",
        "linkinpark",
        look(0x4DFF9C, 0xC2EBD6, 0x9FCFB5, 0x0F8F54, 0x02140B, 0x0A4A2A, [0x4DFF9C, 0x0F8F54, 0xB8FFD8], 0x020A06, Air::Clear, Type::Narrow),
        &[style(Kind::Script), style(Kind::Glide)],
        &[style(Kind::Ticker), style(Kind::Flex)],
        Stage::Band,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x021008, 0x0A3A20], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.3, speed: 0.04, cells: 14 }, colours: [0x0F8F54, 0x4DFF9C], level: BARE },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 24, size: 0.009, speed: 0.1, sway: 0.0 }, colours: [0x4DFF9C, 0x0F8F54], level: LATE },
            Layer { paint: Paint::Skyline { horizon: 0.04, height: 0.49, seed: 19 }, colours: [0x49FF98, 0x073424], level: STEADY },
            Layer { paint: Paint::Rules { n: 4, at: -0.85, gap: 0.038, across: true }, colours: [0x11B874, 0x71FFC4], level: PEAKS },
            Layer { paint: Paint::Scan { gap: 0.012 }, colours: [0x4DFF9C, 0x0F8F54], level: ALWAYS },
            layer(Paint::Set(Scenery::Peaks), 0x41FFA6, 0x188C79, STEADY),
        ],
    ),
    // Acid vapour collects along jagged spoil heaps behind the yard fence.
    song(
        "toxicity",
        "systemofadown",
        look(0xB6FF3C, 0xC9D6A0, 0x98A375, 0x5A8A12, 0x0A1004, 0x2E4A06, [0xB6FF3C, 0x5A8A12, 0xE8FF9A], 0x050802, Air::Haze, Type::Heavy),
        &[style(Kind::Hinge), style(Kind::Slant)],
        &[style(Kind::Stomp), style(Kind::Stardust)],
        Stage::Band,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.65 }, colours: [0x0E1A06, 0x5A8A12], level: STEADY },
            Layer { paint: Paint::Stripes { n: 6, angle: 0.8, speed: 0.01 }, colours: [0x8AB82A, 0x0A1004], level: Level { intro: 0.4, verse: 0.25, build: 0.35, chorus: 0.4, solo: 0.5, outro: 0.3 } },
            Layer { paint: Paint::Ridge { horizon: 0.83, height: 0.56, rough: 0.93, speed: 0.009, rows: 2 }, colours: [0xAFC630, 0x364509], level: STEADY },
            Layer { paint: Paint::Fog { n: 8, y: 0.5, size: 0.45, speed: 0.05 }, colours: [0x5A8A12, 0x1A2A06], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 12, size: 0.012, speed: 0.03, sway: 0.5 }, colours: [0xC9D6A0, 0x5A8A12], level: BARE },
            Layer { paint: Paint::Ribbons { n: 3, y: 0.59, waves: 1.8, speed: 0.09 }, colours: [0xADFF44, 0x6A9804], level: PEAKS },
            Layer { paint: Paint::Fence { top: 0.4, cell: 0.07 }, colours: [0xC8E86A, 0x050802], level: STEADY },
            layer(Paint::Set(Scenery::Furnaces), 0xADF82F, 0x799D24, STEADY),
        ],
    ),
    // Rain outside high belfry windows, dust suspended in the pewter light inside.
    song(
        "forwhomthebelltolls",
        "metallica",
        look(0xE6E0D8, 0xC4BFB8, 0xC4BFB8, 0x9C6662, 0xF2EEE8, 0x3A0A0A, [0x6A7078, 0x8A9098, 0xB4B8BE], 0x070707, Air::Grain, Type::Heavy),
        &[style(Kind::Glide), style(Kind::FollowFocus)],
        &[style(Kind::Poster), style(Kind::Hinge)],
        Stage::Whole,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x14141A, 0x4A4A54], level: STEADY },
            Layer { paint: Paint::Rain { n: 91, slant: 0.23, speed: 0.54 }, colours: [0xD4DEEC, 0x5D6172], level: STEADY },
            Layer { paint: Paint::Arches { n: 3, height: 0.9 }, colours: [0x6A7078, 0x1A1A1E], level: Level { intro: 0.6, verse: 0.35, build: 0.4, chorus: 0.4, solo: 0.7, outro: 0.5 } },
            Layer { paint: Paint::Fog { n: 6, y: 0.55, size: 0.5, speed: 0.03 }, colours: [0x6A7078, 0x2A2A2E], level: STEADY },
            Layer { paint: Paint::Beams { n: 1, from: Edge::Top, spread: 0.12, sweep: 0.02 }, colours: [0xE6E0D8, 0x8A9098], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 25, size: 0.007, speed: 0.043, sway: 0.54 }, colours: [0xE5E8E8, 0x8B99A1], level: BARE },
            layer(Paint::Set(Scenery::Windows), 0xE5EFFF, 0x87A5C1, ALWAYS),
            Layer { paint: Paint::Vignette { reach: 0.4 }, colours: [0x070707, 0x000000], level: STEADY },
        ],
    ),
    // The red trace of a heart monitor over a blue scan and a receding grid.
    song(
        "canyoufeelmyheart",
        "bringmethehorizon",
        look(0xFF4A5E, 0xBCD4EA, 0xA9C0D6, 0xC07E94, 0x5E0A18, 0x5E0A18, [0xC4152A, 0x2F8FD8, 0xBFE6FF], 0x03060C, Air::Clear, Type::Wide),
        &[style(Kind::Glide), style(Kind::Hinge)],
        &[style(Kind::Echo), style(Kind::Flex)],
        Stage::Column,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x03060C, 0x0A1A30], level: STEADY },
            Layer { paint: Paint::Light { at: (0.58, -0.3), r: 0.7 }, colours: [0xC4152A, 0x2F8FD8], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Drop, n: 10, size: 0.02, speed: 0.08, sway: 0.1 }, colours: [0xBFE6FF, 0x2F8FD8], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.48, speed: 0.04, cells: 11 }, colours: [0x941D42, 0xEF4867], level: STEADY },
            Layer { paint: Paint::Scan { gap: 0.024 }, colours: [0x4FB4CC, 0xA23955], level: PEAKS },
            layer(Paint::Set(Scenery::Pulse), 0xFF003F, 0xF7E3FF, ALWAYS),
            Layer { paint: Paint::Vignette { reach: 0.4 }, colours: [0x03060C, 0x000000], level: STEADY },
        ],
    ),
];
