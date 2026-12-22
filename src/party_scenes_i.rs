//! Songs of Sir's Focus playlist drawn by the scene kit, group I (`party_scenes`).

use super::*;

const QUIET: Level = Level { intro: 0.6, verse: 0.3, build: 0.5, chorus: 0.7, solo: 0.9, outro: 0.4 };

pub(super) const SONGS: [Song; 6] = [
    // Amber stage arches and a small audience through the haze of a swing club.
    song(
        "chaboswissenwerderbaboist",
        "martifischer",
        look(0xFFE3A3, 0xF5E6C8, 0xB2A891, 0x8EB69F, 0x062E2A, 0x062E2A, [0xFF9F1C, 0xFFF1D6, 0x12806F], 0x050807, Air::Grain, Type::Retro),
        &[style(Kind::Swing), style(Kind::Echo)],
        &[style(Kind::Flex), style(Kind::Glide)],
        Stage::Cinema,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x1C1306, 0x5A3A0A], level: STEADY },
            Layer { paint: Paint::Light { at: (0.0, 0.55), r: 0.7 }, colours: [0xFFC83D, 0x5A3A0A], level: STEADY },
            Layer { paint: Paint::Arches { n: 3, height: 0.84 }, colours: [0xECB756, 0x421B23], level: STEADY },
            Layer { paint: Paint::Beams { n: 1, from: Edge::Top, spread: 0.6, sweep: 0.03 }, colours: [0xFFF1B0, 0xFFC83D], level: Level { intro: 0.7, verse: 0.3, build: 0.6, chorus: 0.9, solo: 1.0, outro: 0.4 } },
            Layer { paint: Paint::Fog { n: 5, y: 0.5, size: 0.3, speed: 0.03 }, colours: [0x8A6A3A, 0xFFE08A], level: QUIET },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 14, size: 0.03, speed: 0.06, sway: 0.7 }, colours: [0xFFE08A, 0xC9822B], level: QUIET },
            Layer { paint: Paint::Crowd { n: 30, height: 0.31 }, colours: [0x6B3422, 0x110B09], level: PEAKS },
            layer(Paint::Set(Scenery::Piano), 0xFFB456, 0xC8813D, ALWAYS),
            Layer { paint: Paint::Letterbox, colours: [0xFFC83D, 0x050807], level: STEADY },
        ],
    ),
    // Glints of gold rise from a pool of violet stage smoke.
    song(
        "houdini",
        "eminem",
        look(0xFFD36E, 0xE6D8FF, 0xB194E4, 0xAE8CE3, 0x3A1670, 0x3A1670, [0x9B5CFF, 0xFFD36E, 0xFF5CC8], 0x07040E, Air::Haze, Type::Bold),
        &[style(Kind::Script), style(Kind::Flex)],
        &[style(Kind::Stardust), style(Kind::Slant)],
        Stage::Whole,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.55 }, colours: [0x1A0838, 0x4A1A8A], level: STEADY },
            Layer { paint: Paint::Beams { n: 1, from: Edge::Top, spread: 0.5, sweep: 0.03 }, colours: [0xFFF1C8, 0xFFD36E], level: Level { intro: 0.8, verse: 0.5, build: 0.7, chorus: 1.0, solo: 1.0, outro: 0.6 } },
            Layer { paint: Paint::Light { at: (0.0, 0.8), r: 0.6 }, colours: [0xFFD36E, 0x3A1A78], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.0, 0.6), n: 9, turn: 0.032 }, colours: [0xE5C46C, 0x8148CA], level: PEAKS },
            Layer { paint: Paint::Fog { n: 8, y: 0.65, size: 0.35, speed: 0.05 }, colours: [0x7B3FD1, 0xC9A6FF], level: Level { intro: 0.6, verse: 0.4, build: 0.6, chorus: 1.0, solo: 0.9, outro: 0.5 } },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 28, size: 0.016, speed: -0.085, sway: 0.75 }, colours: [0xFFD36E, 0x9B5CFF], level: STEADY },
            layer(Paint::Set(Scenery::Curtains), 0x8B42D4, 0xFDBE4B, STEADY),
        ],
    ),
    // A sunburst and a strip of carnival bulbs over a dotted orange poster.
    song(
        "funfunfun",
        "pharrellwilliams",
        look(0xFFE600, 0xDDF0FF, 0x86B6F4, 0x87B6F1, 0x0A2A6A, 0x0A2A6A, [0xFFE600, 0x2E9BFF, 0xFF6A3D], 0x050A14, Air::Clear, Type::Marker),
        &[style(Kind::Constellation), style(Kind::Ticker)],
        &[style(Kind::Flex), style(Kind::Recoil)],
        Stage::Column,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x0A2A6A, 0x1E6FE0], level: Level { intro: 0.8, verse: 0.5, build: 0.6, chorus: 0.8, solo: 1.0, outro: 0.8 } },
            Layer { paint: Paint::Stripes { n: 7, angle: 0.35, speed: 0.03 }, colours: [0xFFE600, 0x2E9BFF], level: Level { intro: 0.7, verse: 0.3, build: 0.5, chorus: 0.7, solo: 1.0, outro: 0.7 } },
            Layer { paint: Paint::Rays { at: (0.65, 0.05), n: 11, turn: 0.026 }, colours: [0xFFE600, 0xFF6A3D], level: STEADY },
            Layer { paint: Paint::Dots { size: 0.06 }, colours: [0x2E9BFF, 0xFFE600], level: Level { intro: 0.5, verse: 0.2, build: 0.4, chorus: 0.4, solo: 0.8, outro: 0.4 } },
            layer(Paint::Set(Scenery::Confetti), 0xFFD94D, 0x51D0FF, ALWAYS),
            Layer { paint: Paint::Frame { rim: Rim::Bulbs, inset: 0.075 }, colours: [0xFFE600, 0xFF6A3D], level: PEAKS },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 24, size: 0.022, speed: 0.1, sway: 0.7 }, colours: [0xFFE600, 0xFF6A3D], level: STEADY },
        ],
    ),
    // Rose swags hang above the front row of a steel-blue concert hall.
    song(
        "survivoriwillsurvive",
        "gleecast",
        look(0xFFEDE6, 0xC4C8D8, 0xE0A0A8, 0xC47A88, 0xFFFFFF, 0x5A2030, [0xE87A8A, 0xE6E6FF, 0xFFB0A0], 0x0A0608, Air::Edge, Type::Wide),
        &[style(Kind::Spiral), style(Kind::Glide)],
        &[style(Kind::Poster), style(Kind::Echo)],
        Stage::Band,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.55 }, colours: [0x2A1018, 0x7A3A4A], level: STEADY },
            Layer { paint: Paint::Arches { n: 5, height: 0.8 }, colours: [0xE6B0B8, 0x5A6478], level: QUIET },
            Layer { paint: Paint::Truss { lamps: 5 }, colours: [0xFFE6E0, 0xE87A8A], level: Level { intro: 0.6, verse: 0.4, build: 0.7, chorus: 1.0, solo: 1.0, outro: 0.4 } },
            Layer { paint: Paint::Light { at: (-0.6, -0.3), r: 0.5 }, colours: [0xFFD0C8, 0x5A2030], level: STEADY },
            Layer { paint: Paint::Ribbons { n: 3, y: -0.57, waves: 1.55, speed: 0.055 }, colours: [0xF6AFB7, 0xBDBFCC], level: PEAKS },
            layer(Paint::Set(Scenery::Footlights), 0xFFADB5, 0x77DEFF, STEADY),
            Layer { paint: Paint::Crowd { n: 43, height: 0.12 }, colours: [0x834354, 0x240F20], level: STEADY },
        ],
    ),
    // A striped canopy and a midway crowd behind a border of warm fairground lights.
    song(
        "carnival",
        "johnmichaelhowell",
        look(0xFFF1D6, 0xE8C8A8, 0xE4776C, 0xE47F72, 0x7A0F18, 0x7A0F18, [0xE0262F, 0xFFF1D6, 0xFFB03D], 0x0C0505, Air::Haze, Type::Sign),
        &[style(Kind::Recoil), style(Kind::Swing), style(Kind::Poster)],
        &[style(Kind::Flex), style(Kind::Ticker)],
        Stage::Band,
        Exit::Drop,
        &[
            Layer { paint: Paint::Sky { horizon: 0.85 }, colours: [0x1A0608, 0x5A1018], level: STEADY },
            Layer { paint: Paint::Stars { n: 70, drift: 0.003 }, colours: [0xFFF1D6, 0xFFB03D], level: STEADY },
            Layer { paint: Paint::Rays { at: (0.66, 0.5), n: 12, turn: 0.08 }, colours: [0xFFB03D, 0xFFF1D6], level: Level { intro: 0.9, verse: 0.4, build: 0.5, chorus: 0.6, solo: 1.0, outro: 0.6 } },
            Layer { paint: Paint::Stripes { n: 7, angle: 0.17, speed: 0.004 }, colours: [0x84213C, 0x6B5137], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Spark, n: 16, size: 0.02, speed: 0.07, sway: 0.7 }, colours: [0xFFB03D, 0xFFF1D6], level: STEADY },
            layer(Paint::Set(Scenery::Wheel), 0xFFAD49, 0xFF5739, ALWAYS),
            Layer { paint: Paint::Crowd { n: 50, height: 0.24 }, colours: [0x8B2736, 0x180C20], level: PEAKS },
            Layer { paint: Paint::Frame { rim: Rim::Bulbs, inset: 0.035 }, colours: [0xFFF1D6, 0xE0262F], level: Level { intro: 1.0, verse: 0.8, build: 1.0, chorus: 1.2, solo: 1.0, outro: 0.8 } },
        ],
    ),
    // Three brass lamps pick out dust above the rail of an auction hall.
    song(
        "thebidding",
        "tallyhall",
        look(0xF2C14E, 0xD9C3A0, 0xA2A97F, 0x859470, 0x0F2E1C, 0x0F2E1C, [0xFFB347, 0x1F6B45, 0x8A3B1E], 0x060805, Air::Haze, Type::Serif),
        &[style(Kind::Stardust), style(Kind::Hinge)],
        &[style(Kind::Recoil), style(Kind::Blocks), style(Kind::FollowFocus)],
        Stage::Column,
        Exit::Closer,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x0A1A10, 0x1F5A36], level: STEADY },
            Layer { paint: Paint::Dots { size: 0.07 }, colours: [0xB08A5A, 0x2F7A4A], level: Level { intro: 0.5, verse: 0.2, build: 0.3, chorus: 0.3, solo: 0.6, outro: 0.3 } },
            Layer { paint: Paint::Truss { lamps: 3 }, colours: [0xFFDCA2, 0x86502D], level: STEADY },
            Layer { paint: Paint::Beams { n: 1, from: Edge::Top, spread: 0.45, sweep: 0.0 }, colours: [0xF2C14E, 0xB08A5A], level: Level { intro: 0.8, verse: 0.5, build: 0.7, chorus: 1.2, solo: 1.0, outro: 0.5 } },
            Layer { paint: Paint::Light { at: (-0.55, 0.45), r: 0.45 }, colours: [0xF2C14E, 0x5A3A0A], level: STEADY },
            Layer { paint: Paint::Fog { n: 5, y: 0.2, size: 0.3, speed: 0.025 }, colours: [0x8A6A3A, 0xD9C3A0], level: Level { intro: 0.9, verse: 0.7, build: 0.7, chorus: 0.5, solo: 1.0, outro: 0.6 } },
            Layer { paint: Paint::Fall { shape: Shape::Dot, n: 10, size: 0.025, speed: 0.04, sway: 0.6 }, colours: [0xF2C14E, 0xB08A5A], level: QUIET },
            Layer { paint: Paint::Rules { n: 4, at: 0.8, gap: 0.045, across: true }, colours: [0xB77832, 0xF8DA93], level: PEAKS },
            layer(Paint::Set(Scenery::Seats), 0xE09B31, 0x40836E, STEADY),
        ],
    ),
];
