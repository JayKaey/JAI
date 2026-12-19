//! Songs of Sir's Focus playlist drawn by the scene kit, group A (`party_scenes`).

#[allow(unused_imports)]
use super::*;

pub(super) const SONGS: [Song; 2] = [
    // Crab Rave (Noisestorm): a rave on a beach at night. A striped sun sinks into a neon sea, lasers
    // sweep down from the dark, bubbles rise, and a row of crabs dances on the sand; on every drop
    // rings run out from them and the sky flashes. It has no words: its loudness tells a drop.
    song(
        "crabrave",
        "noisestorm",
        look(0xFF5A3C, 0xFFC4A8, 0x6A3A86, 0xFF3D6E, 0x12051A, 0x7A1E3C, [0xFF3D6E, 0x7B2CFF, 0x00E5FF], 0x05020A, Air::Clear, Type::Heavy),
        &[style(Kind::Elastic), style(Kind::Tumble)],
        &[style(Kind::Stomp)],
        125.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.3 }, colours: [0x2A0A4A, 0xFF3D6E], level: STEADY },
            Layer { paint: Paint::Stars { n: 90, drift: 0.004, warp: 0.0 }, colours: [0xFFFFFF, 0xB98CFF], level: Level { intro: 0.9, verse: 0.6, build: 0.6, chorus: 0.4, solo: 0.8, outro: 0.9, beat: 0.0 } },
            Layer { paint: Paint::Sun { at: (0.0, 0.16), r: 0.4, bands: 7 }, colours: [0xFFD23F, 0xFF3D6E], level: STEADY },
            Layer { paint: Paint::Lasers { n: 8, at: (0.0, -1.05), spread: 1.7, sweep: 0.22 }, colours: [0x00E5FF, 0xFF3DF0], level: PEAKS },
            Layer { paint: Paint::Ridge { horizon: 0.42, height: 0.1, rough: 0.0, speed: 0.12, rows: 3 }, colours: [0x00E5FF, 0x1B0B3A], level: STEADY },
            Layer { paint: Paint::Fall { shape: Shape::Bubble, n: 40, size: 0.018, speed: -0.22, sway: 0.6 }, colours: [0x9FF7FF, 0x00E5FF], level: STEADY },
            Layer { paint: Paint::Rings { at: (0.0, 0.72), every: 4, reach: 1.3, width: 0.008 }, colours: [0xFF3D6E, 0x00E5FF], level: PEAKS },
            Layer { paint: Paint::Motif { art: CRAB, at: (0.0, 0.74), size: 0.2, n: 5, moves: Move::Dance }, colours: [0xFF5A3C, 0xFFD23F], level: Level { intro: 1.0, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.9, beat: 0.2 } },
            Layer { paint: Paint::Flash, colours: [0xFF3DF0, 0xFF3DF0], level: PEAKS },
        ],
    ),
    // The Chain (Fleetwood Mac): a desert at dusk. A low red sun behind dunes, dust drifting, a
    // great chain hanging in the sky that swings with the song; on the beat rings run along the sand,
    // and in the bass line at the end the chain swells and the beams come up.
    song(
        "thechain",
        "fleetwoodmac",
        look(0xFFB347, 0xF2E3C6, 0x6B5B4B, 0xC2410C, 0xFFF4E0, 0x5A2A0C, [0xC2410C, 0x7C2D12, 0xF59E0B], 0x080503, Air::Haze, Type::Serif),
        &[style(Kind::Glide), style(Kind::Typeset), style(Kind::Glide), style(Kind::Hinge)],
        &[style(Kind::Iris)],
        96.0,
        &[
            Layer { paint: Paint::Sky { horizon: 0.35 }, colours: [0x1A0B2E, 0xC2410C], level: STEADY },
            Layer { paint: Paint::Sun { at: (0.35, 0.3), r: 0.28, bands: 0 }, colours: [0xFFB347, 0xC2410C], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.48, height: 0.22, rough: 0.15, speed: 0.02, rows: 3 }, colours: [0xF59E0B, 0x3B1F0E], level: STEADY },
            Layer { paint: Paint::Fog { n: 7, y: 0.6, size: 0.3, speed: 0.04 }, colours: [0xC2410C, 0xF2E3C6], level: STEADY },
            Layer { paint: Paint::Beams { n: 4, from: Edge::Bottom, spread: 0.9, sweep: 0.12 }, colours: [0xF59E0B, 0xFFB347], level: Level { intro: 0.2, verse: 0.1, build: 0.5, chorus: 0.8, solo: 1.0, outro: 0.3, beat: 0.3 } },
            Layer { paint: Paint::Rings { at: (0.0, 0.85), every: 2, reach: 1.1, width: 0.006 }, colours: [0xFFB347, 0xC2410C], level: PEAKS },
            Layer { paint: Paint::Motif { art: CHAIN, at: (-0.62, -0.45), size: 0.5, n: 1, moves: Move::Sway }, colours: [0xFFB347, 0xF2E3C6], level: Level { intro: 1.0, verse: 0.45, build: 0.6, chorus: 0.7, solo: 1.0, outro: 0.8, beat: 0.2 } },
        ],
    ),
];

const CRAB: &[Mark] = &[Mark::Glyph { text: "\u{1F980}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main }];

/// A chain hanging from above, and a link of light about its foot.
const CHAIN: &[Mark] = &[
    Mark::Glyph { text: "\u{26D3}", at: (0.0, 0.0), size: 2.0, turn: 0.0, ink: Ink::Main },
    Mark::Ring { at: (0.0, 0.95), r: 0.22, width: 0.05, ink: Ink::Second },
];
