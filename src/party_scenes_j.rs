//! The next twelve Focus recordings. Each scene builds from the horizon towards the listener.

use super::*;
use Kind::*;
use Paint::*;
use Scenery as S;

pub(super) const SONGS: [Song; 12] = [
    // N.I.B. A violet nave, with a blood moon behind the leaded glass.
    song(
        "nib", "blacksabbath",
        look(0xFFEAC5, 0xD5B5F8, 0xBE96DE, 0xFF7763, 0x180C20, 0x46166B, [0xAF51FC, 0xDA273C, 0xE2A057], 0x090411, Air::Haze, Type::Serif),
        &[style(Hinge), style(Glide)], &[style(Stomp), style(Poster)], Stage::Column, Exit::Back,
        &[
            layer(Sky { horizon: 0.62 }, 0x441582, 0xAE2038, STEADY),
            layer(Sun { at: (-0.74, -0.5), r: 0.21, bands: 0 }, 0xFF6741, 0x9C134B, ALWAYS),
            layer(Set(S::Windows), 0xBF7AFF, 0xFF523D, STEADY),
            layer(Fog { n: 5, y: 0.74, size: 0.39, speed: 0.023 }, 0x9C69E1, 0xE94A47, PEAKS),
            layer(Fall { shape: Shape::Ember, n: 34, size: 0.013, speed: -0.13, sway: 0.42 }, 0xFFB163, 0xD82647, LATE),
        ],
    ),
    // An after-hours cabaret. Key lights trace the sung phrases under threadbare curtains.
    song(
        "myalcoholicfriends", "dresdendolls",
        look(0xFFF2CF, 0xE0BEB6, 0xD39B91, 0xEF6D69, 0x1C0B0B, 0x701626, [0xC6152A, 0xEBA85A, 0x82132C], 0x0F0606, Air::Grain, Type::Retro),
        &[style(Swing), style(Script)], &[style(Flex), style(Hinge)], Stage::Whole, Exit::Drop,
        &[
            layer(Dots { size: 0.042 }, 0xA8513A, 0x612129, STEADY),
            layer(Beams { n: 3, from: Edge::Top, spread: 0.65, sweep: 0.035 }, 0xFFC689, 0xC84849, PEAKS),
            layer(Set(S::Curtains), 0xCA2942, 0xFFBD74, ALWAYS),
            layer(Set(S::Piano), 0xFFE8B6, 0xF55447, ALWAYS),
        ],
    ),
    // Two different faces in one mirror, cold green on one side and rose on the other.
    song(
        "devilindisguise", "marino",
        look(0xFFEAB6, 0xD4EFE3, 0xEAA3B5, 0x7CEED0, 0x0B1820, 0x781637, [0xFF3759, 0x24CBB4, 0xFF944F], 0x080810, Air::Edge, Type::Brush),
        &[style(FollowFocus), style(Glide)], &[style(Prism), style(Slant)], Stage::Column, Exit::Slide,
        &[
            layer(Light { at: (-0.8, 0.0), r: 1.45 }, 0x36BFA9, 0x152C4F, BARE),
            layer(Light { at: (0.8, 0.0), r: 1.45 }, 0xE51E3F, 0x852D16, PEAKS),
            layer(Set(S::Facets), 0x5DDCC8, 0xFF3953, ALWAYS),
            layer(Fall { shape: Shape::Shard, n: 20, size: 0.06, speed: 0.08, sway: 0.24 }, 0xC3FFE8, 0xFF4F67, PEAKS),
        ],
    ),
    // Queen's bass line leaves its tracks in black vinyl above a dusty copper floor.
    song(
        "anotheronebitesthedust", "queen",
        look(0xFFF6DE, 0xE6C894, 0xDBA967, 0xFF963F, 0x231308, 0x79370D, [0xF9861B, 0xEE4320, 0xFFDE92], 0x0D0905, Air::Grain, Type::Heavy),
        &[style(Slant), style(Ticker)], &[style(Blocks), style(Recoil), style(Glide)], Stage::Band, Exit::Drop,
        &[
            layer(Rays { at: (-0.92, 0.88), n: 19, turn: 0.017 }, 0xF4A446, 0x7A2C0F, PEAKS),
            layer(Set(S::Record), 0xF4BE72, 0xEE491B, ALWAYS),
            layer(Fog { n: 4, y: 0.86, size: 0.33, speed: 0.042 }, 0xE79F4D, 0xDC412A, STEADY),
            layer(Fall { shape: Shape::Dot, n: 82, size: 0.012, speed: -0.09, sway: 0.7 }, 0xFFF2B6, 0xF68426, PEAKS),
        ],
    ),
    // A wide western horizon with a passing freight line catching the last light.
    song(
        "gunsforhire", "acdc",
        look(0xFFE58F, 0xEADCCE, 0xD5AB89, 0xF37352, 0x201407, 0x8B271C, [0xEC541B, 0xD69D37, 0x235773], 0x100807, Air::Clear, Type::Narrow),
        &[style(Rush), style(Flex)], &[style(Poster), style(Slant)], Stage::Cinema, Exit::Closer,
        &[
            layer(Sky { horizon: 0.48 }, 0x1D3D59, 0xFB5423, ALWAYS),
            layer(Sun { at: (0.64, 0.3), r: 0.33, bands: 0 }, 0xFFD274, 0xFB5423, ALWAYS),
            layer(Ridge { horizon: 0.63, height: 0.37, rough: 0.81, speed: 0.012, rows: 3 }, 0xDD6C3D, 0x201322, STEADY),
            layer(Set(S::Bridge), 0xFFAF52, 0xFF6536, STEADY),
            layer(Letterbox, 0xD27F3C, 0x110B09, ALWAYS),
        ],
    ),
    // Cathedral and concert hall trade light through the song.
    song(
        "rocknrolldamnation", "acdc",
        look(0xFFF6D6, 0xE5CBB3, 0xE3957D, 0xFF6344, 0x240C02, 0x74240D, [0xFF3718, 0xD77D27, 0xFFBE6A], 0x110504, Air::Edge, Type::Sign),
        &[style(Poster), style(Hinge)], &[style(NeonSign), style(Stomp)], Stage::Whole, Exit::Back,
        &[
            layer(Arches { n: 5, height: 0.96 }, 0xEC4B20, 0x351117, STEADY),
            layer(Set(S::Stairs), 0xFFA537, 0xC02A12, ALWAYS),
            layer(Beams { n: 7, from: Edge::Bottom, spread: 1.06, sweep: 0.06 }, 0xFEB15B, 0xF2381F, LATE),
            layer(Crowd { n: 29, height: 0.13 }, 0x090305, 0x471509, STEADY),
        ],
    ),
    // Wet red screen print. A fine trail writes the length of the vocal across its lower edge.
    song(
        "ifyouwantblood", "acdc",
        look(0xFFFFFF, 0xF5CACA, 0xEDA1A8, 0xFF5968, 0x160307, 0x940B21, [0xF51129, 0xD93938, 0xFAE5DC], 0x100307, Air::Grain, Type::Marker),
        &[style(Recoil), style(Poster)], &[style(Stomp), style(Echo), style(Slant)], Stage::Band, Exit::Drop,
        &[
            layer(Stripes { n: 6, angle: -0.42, speed: 0.008 }, 0xAF0A20, 0x590514, STEADY),
            layer(Set(S::Ink), 0xCA0A20, 0xFF4052, ALWAYS),
            layer(Set(S::Pulse), 0xFF2643, 0xFFF1DE, PEAKS),
        ],
    ),
    // Pine silhouettes against a shifting green sky, with a low bank of ground fog.
    song(
        "evilwalks", "acdc",
        look(0xDAFFB3, 0xC7DACB, 0x94C3B4, 0xB8E366, 0x04110D, 0x104842, [0x78C877, 0x167D73, 0x475D9E], 0x020C0D, Air::Haze, Type::Serif),
        &[style(Glide), style(FollowFocus)], &[style(Hinge), style(Spiral)], Stage::Column, Exit::Fade,
        &[
            layer(Sky { horizon: 0.72 }, 0x162544, 0x66BF72, ALWAYS),
            layer(Sun { at: (0.67, -0.43), r: 0.26, bands: 0 }, 0xEAFDBF, 0x57BF83, STEADY),
            layer(Set(S::Pines), 0x6EAB99, 0x091C21, ALWAYS),
            layer(Fog { n: 6, y: 0.69, size: 0.36, speed: -0.032 }, 0xAFE494, 0x4DC3AE, PEAKS),
            layer(Vignette { reach: 0.35 }, 0x073938, 0x010607, STEADY),
        ],
    ),
    // The hot edge of a lava field against a long, purple dusk.
    song(
        "hellaintabadplacetobe", "acdc",
        look(0xFFCF68, 0xFDE1D6, 0xEAA1B1, 0xFF6943, 0x240909, 0x8E1C29, [0xFF4110, 0xDB1560, 0x7933AD], 0x130416, Air::Clear, Type::Retro),
        &[style(Swing), style(Poster)], &[style(Flex), style(Blocks)], Stage::Band, Exit::Slide,
        &[
            layer(Sky { horizon: 0.47 }, 0x522476, 0xEA253F, STEADY),
            layer(Ridge { horizon: 0.8, height: 0.59, rough: 0.75, speed: 0.016, rows: 4 }, 0xF83920, 0x410B31, STEADY),
            layer(Set(S::Fire), 0xFD3425, 0xFFBE3F, ALWAYS),
            layer(Fall { shape: Shape::Ember, n: 32, size: 0.016, speed: -0.17, sway: 0.36 }, 0xFFCC6E, 0xDC1E56, PEAKS),
        ],
    ),
    // A row of amber glasses, neon and smoke at last orders.
    song(
        "haveadrinkonme", "acdc",
        look(0xFFDF94, 0xF3DAC8, 0x82CBC9, 0x38DBDD, 0x051A23, 0x126159, [0xFFAF29, 0xE96112, 0x15B5B4], 0x0A0908, Air::Haze, Type::Brush),
        &[style(NeonSign), style(Glide)], &[style(Swing), style(Recoil), style(Script)], Stage::Whole, Exit::Slide,
        &[
            layer(Light { at: (0.9, -0.68), r: 1.22 }, 0x119695, 0x073849, STEADY),
            layer(Fog { n: 4, y: -0.72, size: 0.32, speed: 0.033 }, 0x4DBEBE, 0xDB6317, PEAKS),
            layer(Set(S::Strings), 0xFFCA7F, 0x29E6E0, PEAKS),
            layer(Set(S::Glass), 0xFFB42D, 0x61EADB, ALWAYS),
        ],
    ),
    // A wall of cabinets. The lights come up behind the audience as the chorus arrives.
    song(
        "letthereberock", "acdc",
        look(0xFFF7D6, 0xFBE099, 0xC2BEDE, 0xFFB838, 0x230A22, 0x902253, [0xFFB213, 0xF02D56, 0x6145F9], 0x0B0611, Air::Edge, Type::Wide),
        &[style(Blocks), style(Slant)], &[style(Poster), style(Rush)], Stage::Column, Exit::Closer,
        &[
            layer(Truss { lamps: 10 }, 0xFFE8A2, 0xB450A5, STEADY),
            layer(Set(S::Speakers), 0xF3AB4E, 0xB057AA, ALWAYS),
            layer(Set(S::Spotlights), 0xFFDE77, 0xEB2972, PEAKS),
            layer(Crowd { n: 37, height: 0.24 }, 0x060407, 0x27142D, STEADY),
        ],
    ),
    // A rolling mill glimpsed through moving ironwork.
    song(
        "warmachine", "acdc",
        look(0xFFAA52, 0xDDDFDE, 0xABBDC4, 0xF38951, 0x160905, 0x663827, [0xEE471B, 0x52859E, 0xF9BD72], 0x060C10, Air::Grain, Type::Heavy),
        &[style(Hinge), style(Ticker)], &[style(Blocks), style(Stomp), style(Poster)], Stage::Band, Exit::Back,
        &[
            layer(Sky { horizon: 0.68 }, 0x406984, 0xDB3C13, ALWAYS),
            layer(Set(S::Furnaces), 0xFF7F18, 0x679CB7, ALWAYS),
            layer(Fall { shape: Shape::Spark, n: 46, size: 0.016, speed: -0.19, sway: 0.5 }, 0xFFE19C, 0xF45221, PEAKS),
            layer(Set(S::Girders), 0xB8DCED, 0xC84620, STEADY),
        ],
    ),
];
