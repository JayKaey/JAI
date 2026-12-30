//! Songs with a show of their own in the party lyrics: what each line is shown in, by the part of
//! the song it stands in, the colours of the whole song, and what stands behind its words. Nothing
//! of a song's words is kept here: the part a line stands in is read from the song itself (its
//! chorus is what comes again). The scene kit follows the mix's phrase breaks. A featured effect
//! keeps its whole line. A style or colours Sir chose himself are his.

use crate::lyric_source::{Line, Lyrics};
use crate::party_scenes::look;
use crate::party_styles::{hurried, sung_lines, Air, Backdrop, Concert, Exit, Kind, Look, Score, Stage, Type};

/// One style for a sung line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot(pub Kind);

/// A song's own show: which song (its title and words of its artist, as `squash` leaves them), its
/// colours, the turns in its verses and choruses, its last line, backdrop and exit.
pub struct Show {
    pub title: &'static str,
    pub artist: &'static str,
    pub look: Option<Look>,
    pub verse: &'static [Shot],
    pub chorus: &'static [Shot],
    pub last: Option<Shot>,
    pub backdrop: Option<Backdrop>,
    pub stage: Stage,
    pub exit: Exit,
}

/// A line in `kind`.
pub(crate) const fn style(kind: Kind) -> Shot {
    Shot(kind)
}

/// A signature style and its two answering styles, one for verses and one for choruses.
macro_rules! own {
    ($title:literal, $artist:literal, $look:ident, $own:ident, $verse:ident, $chorus:ident, $backdrop:ident, $exit:ident) => {
        own!($title, $artist, $look, $own, $verse, $chorus, $backdrop, $exit, Whole)
    };
    ($title:literal, $artist:literal, $look:ident, $own:ident, $verse:ident, $chorus:ident, $backdrop:ident, $exit:ident, $stage:ident) => {
        own!(@set $title, $artist, $look, Kind::$own, $verse, $chorus, Backdrop::$backdrop, $exit, Stage::$stage)
    };
    (@set $title:literal, $artist:literal, $look:expr, $own:expr, $verse:ident, $chorus:ident, $backdrop:expr, $exit:ident, $stage:expr) => {
        Show {
            title: $title,
            artist: $artist,
            look: Some($look),
            verse: &[style($own), style(Kind::$verse)],
            chorus: &[style($own), style(Kind::$chorus)],
            last: Some(style($own)),
            backdrop: Some($backdrop),
            stage: $stage,
            exit: Exit::$exit,
        }
    };
}

/// The lead type and scenery share a design. The two answering styles keep the set.
macro_rules! concert {
    ($title:literal, $artist:literal, $set:ident, $verse:ident, $chorus:ident, $exit:ident, $look:expr) => {
        own!(@set $title, $artist, $look, Kind::Concert(Concert::$set), $verse, $chorus,
            Backdrop::Concert(Concert::$set), $exit, Stage::Concert(Concert::$set))
    };
}

/// Those of them that Sir asked for, as one writes them: known by their sound when they are
/// misheard (`music_memory::known_song`).
pub const BY_NAME: [(&str, &str); 14] = [
    ("Painkiller", "Judas Priest"),
    ("Hell Bent for Leather", "Judas Priest"),
    ("Madhouse", "Anthrax"),
    ("Nightrider", "Venator"),
    ("Black Dog", "Led Zeppelin"),
    ("Dr. Stein", "Helloween"),
    ("Samouraï de l'univers", "Animalize"),
    ("Tarot Woman", "Rainbow"),
    ("Stonehenge", "Spinal Tap"),
    ("Emerald Sword", "Rhapsody of Fire"),
    ("Drink", "Alestorm"),
    ("Dead Skin Mask", "Slayer"),
    ("Rook B1", "PIEchess"),
    ("Big Balls", "AC/DC"),
];

/// Songs with their own staging.
pub const SHOWS: [Show; 52] = [
    Show {
        title: "fairy",
        artist: "johnmichaelhowell",
        look: None,
        verse: &[style(Kind::World)],
        chorus: &[style(Kind::World)],
        last: None,
        backdrop: None,
        stage: Stage::Whole,
        exit: Exit::Any,
    },
    own!("highwaytohell", "acdc", FIRE, Forge, Rush, Stomp, Inferno, Drop, Column),
    Show {
        title: "backinblack",
        artist: "acdc",
        // The two projections share one visor throughout the song.
        look: Some(IRON),
        verse: &[style(Kind::Visor)],
        chorus: &[style(Kind::Repulsor)],
        last: Some(style(Kind::Repulsor)),
        backdrop: Some(Backdrop::Helmet),
        stage: Stage::Whole,
        exit: Exit::Fade,
    },
    own!("paintitblack", "rollingstones", PAINTED, Brushwork, Script, Poster, Paint, Back),
    own!("babyonemoretime", "tenaciousd", PINK_ROCK, Pow, Recoil, Blocks, Stage, Closer),
    own!("aceofspades", "motorhead", CARDS, Deal, Hinge, Slant, Table, Slide),
    own!("thunderstruck", "acdc", STORM, Bolt, Echo, NeonSign, Storm, Closer),
    own!("tnt", "acdc", DYNAMITE, Fuse, Ticker, Stomp, Blast, Drop),
    own!("hellsbells", "acdc", BRONZE, Toll, FollowFocus, Hinge, Belfry, Back, Belfry),
    own!("eyeofthetiger", "survivor", TIGER, Claw, Slant, Recoil, Ring, Slide),
    own!("immigrantsong", "ledzeppelin", NORTH, Runes, Tide, Echo, Aurora, Slide),
    own!("entersandman", "metallica", NIGHTMARE, Sand, Constellation, Stardust, Night, Fade),
    own!("sevennationarmy", "whitestripes", TRICOLOUR, March, Blocks, Stomp, Stripes, Slide),
    own!("bohemianrhapsody", "queen", RHAPSODY, Aria, Constellation, Constellation, Rhapsody, Fade),
    own!("itsmeitsverity", "horrorskunx", VERITY, Vinyl, Hinge, Hinge, Verity, Fade),
    own!("welcometothejungle", "gunsnroses", JUNGLE, Vines, Swing, Rush, Jungle, Drop),
    own!("virtualinsanity", "jamiroquai", WHITE_ROOM, Floor, Glide, Hinge, Room, Slide),
    own!("kickstartmyheart", "motleycrue", REDLINE, Pulse, Rush, Recoil, Speed, Closer),
    own!("takemeout", "franzferdinand", AGITPROP, Diagonal, Slant, Poster, Agitprop, Slide),
    own!("snowman", "sia", FROST, Frost, Script, Stardust, Snowfall, Fade),
    own!("myway", "franksinatra", LOUNGE, Spotlight, FollowFocus, Swing, Lounge, Fade),
    own!("iwasmadeforlovinyou", "kiss", DISCO, Mirrorball, Prism, NeonSign, Dancefloor, Back),
    own!("jukeboxhero", "foreigner", JUKEBOX, Marquee, Poster, NeonSign, Jukebox, Fade),
    own!("loser", "tameimpala", WEB, Comic, Slant, Prism, Rooftops, Slide),
    own!("whativedone", "linkinpark", CREDITS, Credits, Glide, FollowFocus, Cinema, Fade, Cinema),
    concert!("masterofpuppets", "metallica", Marionette, Hinge, Slant, Drop,
        look(0xFFCE76, 0xFFF3DC, 0xDEBFAE, 0xFF5433, 0x16060A, 0x63171C, [0xEC391D, 0xFFB046, 0x982434], 0x16080A, Air::Grain, Type::Narrow)),
    concert!("smokeonthewater", "deeppurple", Cinders, Glide, Swing, Fade,
        look(0xFFBD54, 0xFFF6E0, 0xC6BBDD, 0xF97733, 0x180C24, 0x462446, [0xBB6CF8, 0x4C70C5, 0xFF531E], 0x100C20, Air::Haze, Type::Retro)),
    concert!("moneyfornothing", "direstraits", MusicTv, Hinge, Slant, Back,
        look(0xFFEA46, 0xF9FAFC, 0x8EEFFA, 0xFF398A, 0x100421, 0x381469, [0x24E9FC, 0xFF60A7, 0x7E50FF], 0x08061A, Air::Edge, Type::Heavy)),
    concert!("ridethelightning", "metallica", Strike, Slant, Hinge, Closer,
        look(0xCAFAFF, 0xEFF3FF, 0xA7BEFD, 0x539AFF, 0x040723, 0x142A77, [0x1077FF, 0xA47AFF, 0x6CEAFF], 0x050923, Air::Haze, Type::Heavy)),
    concert!("highvoltage", "acdc", Voltage, Stomp, Slant, Slide,
        look(0xFFEA41, 0xFFF9E5, 0xFFB583, 0xFF5C14, 0x160C04, 0x922E0B, [0xFF5809, 0xFFE129, 0xFF2E12], 0x130908, Air::Edge, Type::Sign)),
    concert!("rocknrollhighschool", "ramones", Chalk, Script, Poster, Slide,
        look(0xFCE573, 0xFFF9EC, 0xA2DEDA, 0xFF6655, 0x130C19, 0x234146, [0x6AC9B6, 0xF97444, 0x9CC8FF], 0x0C1C1D, Air::Grain, Type::Marker)),
    concert!("crazytrain", "ozzyosbourne", Express, Hinge, Stomp, Slide,
        look(0xFF9033, 0xFFEDC4, 0xC4BDCA, 0xF73D28, 0x180815, 0x79192B, [0xDE3819, 0xD7863D, 0x824587], 0x110B18, Air::Grain, Type::Narrow)),
    concert!("girlsgirlsgirls", "motleycrue", Cabaret, Swing, Script, Fade,
        look(0xFF74BB, 0xFFF1FA, 0xBB9CEA, 0xFF1971, 0x15051C, 0x710A46, [0xFA0266, 0x7C33EF, 0xD82042], 0x130418, Air::Haze, Type::Brush)),
    concert!("electriceye", "judaspriest", Scanner, FollowFocus, Hinge, Back,
        look(0x5CFAFF, 0xF2F9FF, 0x92B8CF, 0xFF392D, 0x0C0D16, 0x1B4156, [0x048DE2, 0x83EFF9, 0xFC1328], 0x040E19, Air::Edge, Type::Wide)),
    concert!("sharpdressedman", "zztop", Chrome, Glide, Slant, Slide,
        look(0xFFCA72, 0xFEF5EF, 0xB9C9DB, 0xED152F, 0x0E0309, 0x641427, [0xFF192F, 0xFF963F, 0x675AE9], 0x0F0616, Air::Grain, Type::Retro)),
    concert!("shoutatthedevil", "motleycrue", Brimstone, Poster, Stomp, Closer,
        look(0xFF6450, 0xFFF2DA, 0xDAB8BC, 0xEF1518, 0x110103, 0x6D0C12, [0xED080D, 0xFD6022, 0x89051C], 0x0E0207, Air::Haze, Type::Serif)),
    concert!("spaceoddity", "davidbowie", Weightless, Glide, FollowFocus, Fade,
        look(0xFFD8A3, 0xF5FAFF, 0xADCBEA, 0xFF854E, 0x081323, 0x234074, [0x215BCE, 0x68D8FF, 0xFC9E5D], 0x020614, Air::Clear, Type::Wide)),
    concert!("rainbowinthedark", "dio", Spectrum, Flex, Slant, Back,
        look(0xFFF9E9, 0xF8EEFF, 0xC499EF, 0xFF60AC, 0x0A071A, 0x422C84, [0xED2976, 0x4349EB, 0x25E7B3], 0x060414, Air::Haze, Type::Serif)),
    concert!("painkiller", "judaspriest", Sawblade, Slant, Stomp, Closer,
        look(0xFFD18A, 0xE4F0FF, 0x8EA6C8, 0xFF7A1E, 0x0A0612, 0x5A1026, [0xFF5A14, 0x6E8CC8, 0xC81E28], 0x0C0716, Air::Grain, Type::Heavy)),
    concert!("madhouse", "anthrax", Padded, Hinge, Recoil, Back,
        look(0xFF4B3A, 0xF3EBCB, 0xB5AC8A, 0xC92A20, 0x1A1408, 0x6B6243, [0xE8DDA8, 0x8C8A5A, 0xC92A20], 0x17140C, Air::Grain, Type::Marker)),
    concert!("nightrider", "venator", Headlight, Glide, Slant, Slide,
        look(0xFFF3C4, 0xBFE4FF, 0x6D83B8, 0xFF2D4E, 0x04060F, 0x1C2A5E, [0x3A6BFF, 0xFF2D6E, 0x9AD8FF], 0x04060F, Air::Edge, Type::Wide)),
    concert!("hellbentforleather", "judaspriest", Leather, Stomp, Slant, Closer,
        look(0xFFF2DC, 0xD9DEE8, 0x8D8F9E, 0xE3261A, 0x0A0505, 0x3A1010, [0xFF6A1A, 0xE3261A, 0xFFC04A], 0x0A0606, Air::Grain, Type::Heavy)),
    concert!("blackdog", "ledzeppelin", Hound, FollowFocus, Swing, Fade,
        look(0xFFC255, 0xDDE4EA, 0x8494A6, 0xFFA21E, 0x05070A, 0x24303E, [0x7E93A8, 0xFFA21E, 0x3C4C60], 0x070A0F, Air::Haze, Type::Retro)),
    concert!("drstein", "helloween", Stitches, Hinge, Stomp, Slide,
        look(0xC8FF5A, 0xE4F7D4, 0x7FA98A, 0xA04BFF, 0x050A08, 0x1D4636, [0x5CFF6A, 0xA04BFF, 0x36D6C0], 0x070C0E, Air::Haze, Type::Serif)),
    concert!("samouraidelunivers", "animalize", Katana, Slant, Glide, Slide,
        look(0xFFF4E6, 0xFFB4A4, 0x9C8FC4, 0xF0322E, 0x0A0614, 0x2A1648, [0xF0322E, 0x6A3FD6, 0xFF9A5C], 0x090616, Air::Clear, Type::Brush)),
    concert!("tarotwoman", "rainbow", Tarot, Script, Constellation, Fade,
        look(0xFFE08A, 0xF7ECD2, 0xB49CD8, 0xE8B23C, 0x120820, 0x3B1C5E, [0xE8B23C, 0x7A3FC0, 0xFF7E5C], 0x0D0718, Air::Haze, Type::Serif)),
    concert!("stonehenge", "spinaltap", Megalith, FollowFocus, Hinge, Fade,
        look(0xFFE2A0, 0xE8E4DA, 0x97A3A6, 0xFF9A4A, 0x0A0E12, 0x37474A, [0xFF9A4A, 0x5B7F8C, 0x9C6BB0], 0x0B1016, Air::Haze, Type::Serif)),
    concert!("emeraldsword", "rhapsody", Quest, Script, Glide, Fade,
        look(0xE9FFD0, 0xFFF0CC, 0xB7C9B2, 0x2FE48A, 0x04120C, 0x12543A, [0x2FE48A, 0xFFC96B, 0x3C7FD6], 0x06120F, Air::Haze, Type::Serif)),
    concert!("drink", "alestorm", Tavern, Swing, Stomp, Slide,
        look(0xFFD66B, 0xFFF1D2, 0xC09A6E, 0xE8951E, 0x120803, 0x5A3212, [0xFFB23C, 0x8A4A1E, 0x2E6E86], 0x120A05, Air::Haze, Type::Sign)),
    concert!("deadskinmask", "slayer", Chainsaw, Recoil, Slant, Closer,
        look(0xFFD9A6, 0xEFD2AE, 0xB07F5C, 0xB3201A, 0x140804, 0x5C2A14, [0xFF8A2E, 0xB3201A, 0xFFD07A], 0x120804, Air::Grain, Type::Narrow)),
    Show {
        title: "rookb1",
        artist: "piechess",
        look: Some(look(0xFFD84A, 0xF3E3C6, 0xB99A76, 0xD79A55, 0x170E07, 0x6B4526, [0xD79A55, 0xFFD84A, 0x8A5A34], 0x150D07, Air::Clear, Type::Heavy)),
        // The board tells what is sung: no answering style, or words would leave its tiles.
        verse: &[style(Kind::Concert(Concert::Gambit))],
        chorus: &[style(Kind::Concert(Concert::Gambit))],
        last: None,
        backdrop: Some(Backdrop::Concert(Concert::Gambit)),
        stage: Stage::Concert(Concert::Gambit),
        exit: Exit::Fade,
    },
    Show {
        title: "bigballs",
        artist: "acdc",
        look: Some(look(0xFFE08A, 0xF7EAD0, 0xC2A7B4, 0xE9B95A, 0x1A0710, 0x6A1E36, [0xE9B95A, 0x9A2A4A, 0x4A3A9A], 0x14070E, Air::Clear, Type::Serif)),
        // One evening told from the first word to the last, a ball hopping along on the words.
        verse: &[style(Kind::Concert(Concert::Ballroom))],
        chorus: &[style(Kind::Concert(Concert::Ballroom))],
        last: None,
        backdrop: Some(Backdrop::Concert(Concert::Ballroom)),
        stage: Stage::Concert(Concert::Ballroom),
        exit: Exit::Fade,
    },
];

/// Lamplight on cream paper, blue-green shadows and the red of the recording eye.
const VERITY: Look = crate::party_scenes::look(
    0xFFD66C, 0xFFF4D9, 0xABD9DB, 0xFF7763, 0x150F21, 0x492337,
    [0x42E6CC, 0xFFB559, 0xD95345], 0x090D1D, Air::Plain, Type::Retro,
);

/// Fire: yellow-hot words, red ones gone by, on embers.
const FIRE: Look = Look {
    sung: [0xFF, 0xD2, 0x3C],
    past: [0xE0, 0x3A, 0x10],
    next: [0xB0, 0x30, 0x10],
    mark: [0xFF, 0x7A, 0x10],
    on_mark: [0x1A, 0x04, 0x00],
    depth: [0xC8, 0x2A, 0x08],
    glow: [[0xFF, 0x5A, 0x10], [0xD0, 0x20, 0x08], [0xFF, 0xA0, 0x20]],
    ground: [0x12, 0x04, 0x02],
    air: Air::Grain,
    letters: Type::Heavy,
};
/// An iron suit's helmet: the visor's cyan light and its white heart, hot-rod red, a night sky's blue.
const IRON: Look = Look {
    sung: [0xE8, 0xFF, 0xFF],
    past: [0x4C, 0xF4, 0xFF],
    next: [0x58, 0x9A, 0xAA],
    mark: [0xB3, 0x12, 0x1B],
    on_mark: [0xFF, 0xE7, 0xA0],
    depth: [0x4A, 0x08, 0x0C],
    glow: [[0xB3, 0x12, 0x1B], [0x1E, 0x4E, 0x8C], [0x4C, 0xF4, 0xFF]],
    ground: [0x03, 0x05, 0x08],
    air: Air::Edge,
    letters: Type::Wide,
};
/// White on black, the red of a door.
const PAINTED: Look = Look {
    sung: [0xF4, 0xF0, 0xEA],
    past: [0xD0, 0x1C, 0x22],
    next: [0x7A, 0x16, 0x1A],
    mark: [0xD0, 0x1C, 0x22],
    on_mark: [0xFA, 0xF6, 0xF0],
    depth: [0x5A, 0x0C, 0x10],
    glow: [[0xB0, 0x10, 0x18], [0x40, 0x40, 0x44], [0x80, 0x10, 0x18]],
    ground: [0x04, 0x04, 0x05],
    air: Air::Grain,
    letters: Type::Bold,
};
/// Hot pink and white under stage lights.
const PINK_ROCK: Look = Look {
    sung: [0xFF, 0x3C, 0xB4],
    past: [0xF2, 0xEE, 0xF6],
    next: [0x8C, 0x8A, 0x96],
    mark: [0xFF, 0x3C, 0xB4],
    on_mark: [0x14, 0x02, 0x0E],
    depth: [0x7A, 0x1E, 0xC8],
    glow: [[0xFF, 0x2E, 0xA8], [0x8A, 0x2A, 0xE0], [0xFF, 0x8A, 0xD0]],
    ground: [0x08, 0x02, 0x08],
    air: Air::Edge,
    letters: Type::Heavy,
};
/// A card's white and red, the gold of a chip, the green of the table.
const CARDS: Look = Look {
    sung: [0xF6, 0xF2, 0xE6],
    past: [0xD8, 0x12, 0x1E],
    next: [0x8A, 0x10, 0x16],
    mark: [0xE8, 0xC2, 0x5A],
    on_mark: [0x08, 0x08, 0x08],
    depth: [0x2A, 0x6A, 0x3C],
    glow: [[0xC0, 0x10, 0x18], [0x1E, 0x5A, 0x30], [0xE0, 0xC0, 0x60]],
    ground: [0x03, 0x06, 0x04],
    air: Air::Grain,
    letters: Type::Heavy,
};
/// White lightning and electric blue in a night of storm.
const STORM: Look = Look {
    sung: [0xEC, 0xF6, 0xFF],
    past: [0x6C, 0x9E, 0xFF],
    next: [0x34, 0x48, 0x84],
    mark: [0x9C, 0xC8, 0xFF],
    on_mark: [0x02, 0x06, 0x14],
    depth: [0x2A, 0x4A, 0xC8],
    glow: [[0x7A, 0xB4, 0xFF], [0x3A, 0x5A, 0xE0], [0xD8, 0xE8, 0xFF]],
    ground: [0x02, 0x03, 0x08],
    air: Air::Edge,
    letters: Type::Heavy,
};
/// The yellow of a flash, dynamite's red, smoke.
const DYNAMITE: Look = Look {
    sung: [0xFF, 0xE0, 0x30],
    past: [0xE8, 0x2A, 0x1A],
    next: [0x8A, 0x20, 0x14],
    mark: [0xE8, 0x2A, 0x1A],
    on_mark: [0xFF, 0xF4, 0xD0],
    depth: [0xB0, 0x18, 0x0C],
    glow: [[0xFF, 0x6A, 0x14], [0xE0, 0x24, 0x10], [0xFF, 0xC0, 0x30]],
    ground: [0x0A, 0x05, 0x03],
    air: Air::Grain,
    letters: Type::Narrow,
};
/// Old bronze in the dark of a tower, a red storm far off.
const BRONZE: Look = Look {
    sung: [0xFF, 0xCC, 0x78],
    past: [0xA8, 0x76, 0x44],
    next: [0x5A, 0x40, 0x28],
    mark: [0xC8, 0x8A, 0x3C],
    on_mark: [0x10, 0x08, 0x04],
    depth: [0x6A, 0x3E, 0x18],
    glow: [[0xC0, 0x80, 0x30], [0x6A, 0x1A, 0x10], [0xFF, 0xD0, 0x80]],
    ground: [0x05, 0x03, 0x02],
    air: Air::Haze,
    letters: Type::Serif,
};
/// Cool steel in a boxing ring: the white of its one hard light, the blue of rope and blade.
const TIGER: Look = Look {
    sung: [0xE6, 0xF0, 0xFA],
    past: [0x86, 0xA6, 0xC6],
    next: [0x3A, 0x4C, 0x5E],
    mark: [0x8C, 0xB8, 0xE6],
    on_mark: [0x04, 0x08, 0x0C],
    depth: [0x2E, 0x4A, 0x68],
    glow: [[0x9A, 0xC0, 0xE8], [0x2A, 0x3E, 0x58], [0xE8, 0xF2, 0xFF]],
    ground: [0x04, 0x07, 0x0A],
    air: Air::Grain,
    letters: Type::Narrow,
};
/// Ice, the green and violet of the northern lights, a dark sea.
const NORTH: Look = Look {
    sung: [0xDC, 0xFF, 0xF6],
    past: [0x4C, 0xE0, 0xA8],
    next: [0x2A, 0x5A, 0x7A],
    mark: [0x6C, 0xD8, 0xFF],
    on_mark: [0x02, 0x10, 0x14],
    depth: [0x1A, 0x6A, 0x8A],
    glow: [[0x3C, 0xF0, 0xA0], [0x7A, 0x4A, 0xE0], [0x9C, 0xE8, 0xFF]],
    ground: [0x01, 0x05, 0x08],
    air: Air::Haze,
    letters: Type::Wide,
};
/// Moonlight and sand in a midnight blue.
const NIGHTMARE: Look = Look {
    sung: [0xF2, 0xE8, 0xCC],
    past: [0xCC, 0xA2, 0x62],
    next: [0x3A, 0x42, 0x64],
    mark: [0xCC, 0xA2, 0x62],
    on_mark: [0x06, 0x06, 0x10],
    depth: [0x24, 0x2E, 0x5E],
    glow: [[0x5A, 0x6A, 0xC0], [0xC8, 0x9A, 0x50], [0x2E, 0x2E, 0x70]],
    ground: [0x02, 0x02, 0x06],
    air: Air::Grain,
    letters: Type::Bold,
};
/// Red, white and black, nothing else.
const TRICOLOUR: Look = Look {
    sung: [0xF6, 0xF2, 0xEE],
    past: [0xD8, 0x10, 0x18],
    next: [0x5A, 0x08, 0x0C],
    mark: [0xD8, 0x10, 0x18],
    on_mark: [0xF6, 0xF2, 0xEE],
    depth: [0x9A, 0x0A, 0x10],
    glow: [[0xD8, 0x10, 0x18], [0x48, 0x44, 0x44], [0xF6, 0xF2, 0xEE]],
    ground: [0x04, 0x02, 0x02],
    air: Air::Edge,
    letters: Type::Heavy,
};
/// Moonlight and old gold above dark water.
const RHAPSODY: Look = Look {
    sung: [0xFF, 0xD6, 0x82],
    past: [0xC2, 0xD8, 0xF9],
    next: [0x86, 0xA6, 0xCC],
    mark: [0x64, 0x8B, 0xEA],
    on_mark: [0xFF, 0xF8, 0xDF],
    depth: [0x18, 0x15, 0x36],
    glow: [[0x26, 0x3E, 0x92], [0x81, 0x3C, 0xA8], [0x04, 0x12, 0x33]],
    ground: [0x02, 0x04, 0x10],
    air: Air::Haze,
    letters: Type::Serif,
};
/// Acid green leaves and a city's neon pink.
const JUNGLE: Look = Look {
    sung: [0xB8, 0xFF, 0x3C],
    past: [0xFF, 0x2E, 0x7A],
    next: [0x2A, 0x6A, 0x2A],
    mark: [0xFF, 0x2E, 0x7A],
    on_mark: [0x02, 0x08, 0x02],
    depth: [0x1A, 0x5A, 0x1A],
    glow: [[0x5A, 0xFF, 0x3A], [0xFF, 0x2E, 0x7A], [0x18, 0x50, 0x20]],
    ground: [0x01, 0x04, 0x01],
    air: Air::Grain,
    letters: Type::Heavy,
};
/// A white room: ink, greys and one red.
const WHITE_ROOM: Look = Look {
    sung: [0x16, 0x16, 0x1C],
    past: [0x6A, 0x6E, 0x78],
    next: [0x9A, 0x9E, 0xA8],
    mark: [0xE0, 0x30, 0x22],
    on_mark: [0xFA, 0xFA, 0xF8],
    depth: [0x8A, 0x8E, 0x98],
    glow: [[0xC4, 0xC8, 0xD0]; 3],
    ground: [0xF4, 0xF4, 0xF2],
    air: Air::Plain,
    letters: Type::Wide,
};
/// A heart monitor's red and chrome.
const REDLINE: Look = Look {
    sung: [0xFF, 0x30, 0x3C],
    past: [0xF0, 0xF0, 0xF4],
    next: [0x6A, 0x14, 0x1A],
    mark: [0xFF, 0x30, 0x3C],
    on_mark: [0x0A, 0x02, 0x02],
    depth: [0x9A, 0x0C, 0x14],
    glow: [[0xFF, 0x20, 0x30], [0xA0, 0xA4, 0xB0], [0xFF, 0x80, 0x40]],
    ground: [0x05, 0x02, 0x03],
    air: Air::Edge,
    letters: Type::Heavy,
};
/// A cream paper poster, black ink and one red.
const AGITPROP: Look = Look {
    sung: [0x16, 0x12, 0x10],
    past: [0xD2, 0x1C, 0x1C],
    next: [0x8A, 0x80, 0x70],
    mark: [0xD2, 0x1C, 0x1C],
    on_mark: [0xF0, 0xE6, 0xD0],
    depth: [0xB8, 0xAE, 0x98],
    glow: [[0xD2, 0x1C, 0x1C], [0x2A, 0x26, 0x22], [0x16, 0x12, 0x10]],
    ground: [0xF0, 0xE6, 0xD0],
    air: Air::Plain,
    letters: Type::Narrow,
};
/// Snow, ice blue and a far rose light.
const FROST: Look = Look {
    sung: [0xF4, 0xFA, 0xFF],
    past: [0x9A, 0xC8, 0xF0],
    next: [0x4A, 0x6A, 0x8A],
    mark: [0xC8, 0xE4, 0xFF],
    on_mark: [0x0A, 0x14, 0x22],
    depth: [0x5A, 0x8A, 0xC0],
    glow: [[0xA8, 0xD8, 0xFF], [0xF0, 0xC8, 0xE8], [0x6A, 0x9A, 0xD8]],
    ground: [0x04, 0x07, 0x0C],
    air: Air::Haze,
    letters: Type::Serif,
};
/// A smoky club: amber light and brass against cool blue smoke in the dark.
const LOUNGE: Look = Look {
    sung: [0xFF, 0xE6, 0xB0],
    past: [0xD8, 0xA8, 0x5A],
    next: [0x8A, 0x70, 0x40],
    mark: [0xB0, 0x84, 0x40],
    on_mark: [0x0C, 0x08, 0x04],
    depth: [0x1C, 0x2A, 0x50],
    glow: [[0xE8, 0xA2, 0x48], [0x3A, 0x5C, 0xB8], [0x9A, 0xBC, 0xFF]],
    ground: [0x03, 0x05, 0x0E],
    air: Air::Haze,
    letters: Type::Serif,
};
/// A disco's magenta, violet and a mirror's white.
const DISCO: Look = Look {
    sung: [0xFF, 0xF0, 0xFF],
    past: [0xFF, 0x3C, 0xC8],
    next: [0x5A, 0x2A, 0x8A],
    mark: [0x8A, 0x3C, 0xFF],
    on_mark: [0xFF, 0xFF, 0xFF],
    depth: [0x4A, 0x1A, 0x9A],
    glow: [[0xFF, 0x3C, 0xC8], [0x6A, 0x3C, 0xFF], [0x3C, 0xD8, 0xFF]],
    ground: [0x04, 0x01, 0x06],
    air: Air::Edge,
    letters: Type::Retro,
};
/// A marquee's tungsten gold over an arena's velvet dark, its chrome, a curtain's crimson.
const JUKEBOX: Look = Look {
    sung: [0xFF, 0xE4, 0xB0],
    past: [0xFF, 0xB8, 0x4D],
    next: [0xC4, 0x8E, 0x40],
    mark: [0xFF, 0xB8, 0x4D],
    on_mark: [0x14, 0x0C, 0x06],
    depth: [0x8C, 0x14, 0x22],
    glow: [[0xFF, 0xB8, 0x4D], [0x8C, 0x14, 0x22], [0xD8, 0xDC, 0xE4]],
    ground: [0x0B, 0x09, 0x0C],
    air: Air::Grain,
    letters: Type::Sign,
};
/// A comic's paper white and its inks, a hero's crimson and cobalt, on the black of a city at dusk.
const WEB: Look = Look {
    sung: [0xF7, 0xF7, 0xF2],
    past: [0xE1, 0x1D, 0x2E],
    next: [0x6A, 0x80, 0xC4],
    mark: [0xE1, 0x1D, 0x2E],
    on_mark: [0xF7, 0xF7, 0xF2],
    depth: [0x1B, 0x3B, 0x8C],
    glow: [[0xE1, 0x1D, 0x2E], [0x1B, 0x3B, 0x8C], [0xF7, 0xF7, 0xF2]],
    ground: [0x0B, 0x0D, 0x14],
    air: Air::Plain,
    letters: Type::Narrow,
};
/// A film's end credits: cool white and silver on a cinema's black, slate smoke.
const CREDITS: Look = Look {
    sung: [0xF2, 0xF6, 0xFA],
    past: [0xA8, 0xB0, 0xBA],
    next: [0x78, 0x80, 0x8C],
    mark: [0xC8, 0xD4, 0xE0],
    on_mark: [0x06, 0x07, 0x09],
    depth: [0x2C, 0x34, 0x3E],
    glow: [[0x9C, 0xB4, 0xD0], [0x3A, 0x44, 0x52], [0xE6, 0xEE, 0xF6]],
    ground: [0x02, 0x02, 0x03],
    air: Air::Grain,
    letters: Type::Wide,
};

/// Lower case letters and figures alone, the marks on a few letters taken off.
pub(crate) fn squash(text: &str) -> String {
    text.to_lowercase().chars().map(|c| match c {
        'ä' | 'á' | 'à' | 'â' | 'å' | 'ã' => 'a',
        'ñ' => 'n',
        'ç' => 'c',
        'ö' | 'ó' | 'ò' | 'ô' | 'ø' => 'o',
        'ü' | 'ú' | 'ù' | 'û' => 'u',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'ı' => 'i',
        other => other,
    }).filter(char::is_ascii_alphanumeric).collect()
}

/// Use the same title for matching and for the lettering during a break.
pub(crate) fn name(title: &str) -> &str {
    let end = [" - ", "(", "[", "–", "—"].iter().filter_map(|cut| title.find(cut)).filter(|at| *at > 0).min();
    title[..end.unwrap_or(title.len())].trim()
}

fn song_words(text: &str) -> String {
    let s = squash(text);
    if s.contains("rollhighschool") {
        s.replace("rockandrollhighschool", "rocknrollhighschool").replace("rockrollhighschool", "rocknrollhighschool")
    } else {
        s
    }
}

/// The show of this song, if it has one (its own, or one the scene kit draws).
pub fn of(title: &str, artist: &str) -> Option<&'static Show> {
    let title = song_words(name(title));
    // “Dio” on its own or credited in full, never the middle of “Radiohead”.
    if title == "rainbowinthedark" && !artist.split(|c: char| !c.is_alphanumeric()).any(|name| name.eq_ignore_ascii_case("dio")) {
        return None;
    }
    let artist = squash(artist);
    SHOWS.iter().chain(crate::party_scenes::songs().map(|song| &song.show)).find(|show| show.title == title && artist.contains(show.artist))
}

/// Each sung line's part: whether it stands in the chorus, and which of its part it is (in the
/// chorus, which line of the chorus as it was first sung; in a verse, counted from its start).
fn parts(lines: &[&Line]) -> Vec<(bool, usize)> {
    let said: Vec<String> = lines.iter().map(|l| squash(&l.text)).collect();
    let again: Vec<bool> = said.iter().map(|s| !s.is_empty() && said.iter().filter(|o| *o == s).count() > 1).collect();
    let at = |i: Option<usize>| i.and_then(|i| again.get(i)).copied().unwrap_or(false);
    // (A line that comes again beside another that does is the chorus, and so is one between two
    // of it; one alone that comes again is not.)
    let chorus: Vec<bool> = (0..lines.len()).map(|i| (again[i] && (at(i.checked_sub(1)) || at(Some(i + 1)))) || (at(i.checked_sub(1)) && at(Some(i + 1)))).collect();
    let first: Vec<usize> = (0..lines.len()).skip_while(|i| !chorus[*i]).take_while(|i| chorus[*i]).collect();
    let (mut out, mut run) = (Vec::new(), 0);
    for i in 0..lines.len() {
        run = if i > 0 && chorus[i] == chorus[i - 1] { run + 1 } else { 0 };
        if !chorus[i] {
            out.push((false, run));
            continue;
        }
        // (The same words right after themselves are the next line of the chorus.)
        let streak = (0..i).rev().take_while(|j| said[*j] == said[i]).count();
        out.push((true, first.iter().position(|j| said[*j] == said[i]).map_or(run, |k| k + streak)));
    }
    out
}

/// Where the singing begins.
pub fn first_line(lyrics: &Lyrics) -> Option<f32> {
    sung_lines(lyrics).first().map(|line| line.at)
}

/// Where each chorus of a song lies (from, until, in s), and its longest stretch without words between two lines: its solo.
pub fn places(lyrics: &Lyrics) -> (Vec<(f32, f32)>, Option<(f32, f32)>) {
    let lines = sung_lines(lyrics);
    let parts = parts(&lines);
    let begins = |i: usize| parts[i].0 && (parts[i].1 == 0 || i == 0 || !parts[i - 1].0);
    let ends = |line: &Line| line.words.last().map_or(line.at + 0.07 * line.text.chars().count() as f32, |(_, until)| *until);
    let gaps = lines.windows(2).map(|pair| (ends(pair[0]), pair[1].at)).filter(|(from, until)| until - from > 12.0);
    let solo = gaps.max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
    // (To the end of its last line, never into the one after it.)
    let until = |i: usize| {
        let last = (i + 1..lines.len()).take_while(|next| parts[*next].0 && !begins(*next)).last().unwrap_or(i);
        lines.get(last + 1).map_or(f32::MAX, |next| next.at - 0.3).min(ends(lines[last]) + 0.8)
    };
    ((0..lines.len()).filter(|i| begins(*i)).map(|i| (lines[i].at, until(i))).collect(), solo)
}

/// Shows `score` (the song `lyrics`) as `show` has it.
pub fn stage(score: &mut Score, lyrics: &Lyrics, show: &Show) {
    let lines = sung_lines(lyrics);
    let parts = parts(&lines);
    score.film = show.verse.first().is_some_and(|s| s.0 == Kind::World);
    let scene = matches!(show.backdrop, Some(Backdrop::Scene(_)));
    let story = show.backdrop.is_some_and(Backdrop::continuous);
    const STEADY: [Kind; 6] = [Kind::Slant, Kind::Flex, Kind::Hinge, Kind::Poster, Kind::Reel, Kind::Glide];
    let mut previous = None;
    let mut section = None;
    let mut cue = 0;
    let groups = score.phrases.chunk_by_mut(|a, b| a.line == b.line && (!scene || a.kind == b.kind));
    for (turn, group) in groups.enumerate() {
        let line = group[0].line;
        let (chorus, offset) = parts[line];
        let (shots, other) = if chorus { (show.chorus, show.verse) } else { (show.verse, show.chorus) };
        let entering = section.replace(chorus) != Some(chorus);
        if entering { cue = offset; }
        let last = show.last.filter(|_| line + 1 == lines.len());
        let mixed = group[0].kind;
        let quick = group.iter().any(|p| hurried(&score.words[p.first..p.first + p.n].iter().map(|w| w.from).collect::<Vec<_>>()));
        let fits = |kind: Kind| {
            Some(kind) != previous && (!quick || kind.calm())
                && (show.stage == Stage::Whole || kind != Kind::Highlighter)
        };
        let lead = shots.first().map_or(Kind::Reel, |s| s.0);
        // Scenes use their own lettering for three turns in four. Genres have one
        // style at a time and trade places with the mix. A story keeps both voices.
        let scheduled = story || if shots.len() > 1 { entering || turn % 4 != 3 } else { turn % 2 == 0 };
        let kind = if score.film {
            Kind::World
        } else if show.backdrop == Some(Backdrop::Helmet) {
            // A full page or a flying word would cover the instruments. Both projections
            // hold a complete phrase still, even in a fast passage.
            let projection = last.map_or(lead, |s| s.0);
            if fits(projection) { projection } else if projection == Kind::Visor { Kind::Repulsor } else { Kind::Visor }
        } else if !scene && !story {
            // Give the signature effect the first and last lines, every title
            // refrain (even a single repeated line), and three lines out of four.
            let answer = shots.get(1).filter(|s| !scheduled && last.is_none() && fits(s.0));
            answer.filter(|_| !song_words(&lines[line].text).contains(show.title)).map_or(lead, |s| s.0)
        } else {
            let own = last.or_else(|| shots.get(cue % shots.len().max(1)).copied()).map_or(lead, |s| s.0);
            // In a fast passage try the other section's readable lettering before
            // leaving the song's palette of styles.
            let reserve = other.iter().filter(|_| quick && shots.len() > 1);
            let mut choices = std::iter::once(own).chain(shots.iter().chain(reserve).map(|s| s.0));
            if let Some(selected) = choices.find(|&k| scheduled && fits(k)) {
                cue += 1;
                selected
            } else if fits(mixed) && !shots.iter().chain(other).any(|s| s.0 == mixed) {
                mixed
            } else {
                let (before, after) = STEADY.split_at(turn % STEADY.len());
                *after.iter().chain(before).find(|&&k| k != own && fits(k)).unwrap()
            }
        };
        for p in group {
            (p.kind, p.letters, p.swapped, p.chorus) = (kind, None, false, chorus);
            if show.backdrop == Some(Backdrop::Table) {
                // Some word timings run the last syllable all the way through a solo.
                p.until = p.until.min(score.words[p.first + p.n - 1].from + 3.2);
            }
        }
        previous = Some(kind);
    }
    (score.backdrop, score.stage, score.exit) = (show.backdrop, show.stage, show.exit);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_song_known_by_name_has_its_show() {
        for (title, artist) in BY_NAME {
            assert!(of(title, artist).is_some(), "{title} by {artist}");
        }
    }
    use crate::party_styles::score;

    /// A song of these lines, one every four seconds, its own words made up.
    fn song(lines: &[&str]) -> Lyrics {
        Lyrics { lines: lines.iter().enumerate().map(|(i, text)| Line { at: 2.0 + 4.0 * i as f32, text: text.to_string(), words: Vec::new() }).collect(), source: "test".into(), placed: true }
    }

    const VERSE: [&str; 3] = ["the lantern sways above the gate", "a river hums beneath the stones", "we count the windows one by one"];
    const CHORUS: [&str; 3] = ["oh paper moon", "hold the silver line", "and never let it go"];

    /// Where "jump to the chorus", "skip to the solo" and "skip the intro" go.
    #[test]
    fn a_songs_places_are_read_from_its_words() {
        let mut sung = song(&[VERSE[0], VERSE[1], CHORUS[0], CHORUS[1], CHORUS[2], VERSE[2], CHORUS[0], CHORUS[1], CHORUS[2]]);
        // (Thirty seconds without singing before the last chorus.)
        for line in &mut sung.lines[6..] {
            line.at += 30.0;
        }
        let (choruses, solo) = places(&sung);
        assert_eq!(choruses.iter().map(|at| at.0).collect::<Vec<_>>(), [10.0, 56.0]);
        assert!(choruses[0].1 > 18.0 && choruses[0].1 < 25.0 && choruses[1].1 > 64.0, "each ends with its last line: {choruses:?}");
        assert!(solo.is_some_and(|(from, until)| (22.0..28.0).contains(&from) && until == 56.0), "{solo:?}");
        assert_eq!(first_line(&sung), Some(2.0));
        assert_eq!(places(&song(&VERSE)).1, None, "no gap, no solo");
    }

    #[test]
    fn a_show_is_found_by_its_title_and_artist() {
        assert_eq!(of("Fairy", "John Michael Howell").map(|s| s.title), Some("fairy"));
        assert_eq!(of("Highway to Hell", "AC/DC").map(|s| s.title), Some("highwaytohell"));
        assert_eq!(of("...Baby One More Time (from Kung Fu Panda 4)", "Tenacious D").map(|s| s.title), Some("babyonemoretime"));
        assert_eq!(of("Paint It, Black", "The Rolling Stones").map(|s| s.title), Some("paintitblack"));
        assert_eq!(of("Ace of Spades", "Motörhead").map(|s| s.title), Some("aceofspades"));
        assert_eq!(of("Back In Black - Remastered", "AC/DC").map(|s| s.title), Some("backinblack"));
        assert_eq!(of("Juke Box Hero", "Foreigner").map(|s| s.title), Some("jukeboxhero"));
        assert_eq!(of("Loser", "Tame Impala").map(|s| (s.title, s.backdrop)), Some(("loser", Some(Backdrop::Rooftops))));
        assert_eq!(of("What I've Done", "Linkin Park").map(|s| (s.stage, s.exit)), Some((Stage::Cinema, Exit::Fade)));
        // (Another singer's song of the same name, and another song of the same singer, have none.)
        assert!(of("...Baby One More Time", "Britney Spears").is_none());
        assert!(of("Fairytale", "John Michael Howell").is_none());
        assert!(of("", "").is_none());
    }

    #[test]
    fn concert_titles_find_their_own_lettering_and_stage() {
        use Concert::*;
        for (title, artist, set) in [
            ("Master Of Puppets", "Metallica", Marionette),
            ("Smoke On The Water - Remastered 2012", "Deep Purple", Cinders),
            ("Money For Nothing - Edit", "Dire Straits", MusicTv),
            ("Ride the Lightning [Live]", "Metallica", Strike),
            ("High Voltage", "AC/DC", Voltage),
            ("Rock 'n' Roll High School", "Ramones", Chalk),
            ("Rock and Roll Highschool", "The Ramones", Chalk),
            ("Rock & Roll High School", "Ramones", Chalk),
            ("Crazy Train – Live", "Ozzy Osbourne", Express),
            ("Girls, Girls, Girls", "Mötley Crüe", Cabaret),
            ("Electric Eye", "Judas Priest", Scanner),
            ("Sharp Dressed Man (2008 Remaster)", "ZZ Top", Chrome),
            ("Shout at the Devil", "Motley Crue", Brimstone),
            ("Space Oddity — Remaster", "David Bowie", Weightless),
            ("Rainbow in the Dark", "DIO", Spectrum),
            ("Painkiller (Remastered 2001)", "Judas Priest", Sawblade),
            ("Madhouse", "Anthrax", Padded),
            ("Night Rider", "Venator", Headlight),
            ("Hell Bent For Leather - Live", "Judas Priest", Leather),
            ("Black Dog - Remaster", "Led Zeppelin", Hound),
            ("Dr. Stein", "Helloween", Stitches),
            ("Samouraï de l’univers", "Animalize", Katana),
            ("SAMOURAI DE L'UNIVERS", "Animalize", Katana),
            ("Tarot Woman", "Rainbow", Tarot),
            ("Stonehenge", "Spın\u{308}al Tap", Megalith),
            ("Emerald Sword", "Rhapsody Of Fire", Quest),
            ("Drink", "Alestorm", Tavern),
            ("Dead Skin Mask", "Slayer", Chainsaw),
            ("Rook B1", "PIEchess, GothamChess", Gambit),
            ("Big Balls", "AC/DC", Ballroom),
        ] {
            let show = of(title, artist).unwrap_or_else(|| panic!("{title} by {artist}"));
            let lead = Kind::Concert(set);
            assert_eq!(show.stage, Stage::Concert(set));
            assert_eq!(show.backdrop, Some(Backdrop::Concert(set)));
            assert_eq!(Kind::turns(lead.name()), [lead]);
            assert!(lead.calm() && !Kind::turns("").contains(&lead));
            assert!(of(title, "Max Mustermann").is_none());
            let words = song(&["first", "second", "third", name(title), "fifth"]);
            let mut s = score(&words, &[Kind::Glide], 3);
            let original = s.words.clone();
            stage(&mut s, &words, show);
            assert_eq!(s.words, original);
            assert!(s.phrases.iter().all(|p| p.kind == lead), "{title}");
        }
        assert!(of("High Voltage", "Linkin Park").is_none());
        assert!(of("Rainbow in the Dark", "Radiohead").is_none());
        assert!(of("Rainbow in the Dark", "Dion").is_none());
        assert!(of("Electric Eyes", "Judas Priest").is_none());
        assert_eq!(Kind::named("M T V"), Some(Kind::Concert(MusicTv)));
    }

    /// The sixteen of the Focus playlist (2026-12-19), as the player names them, each with a
    /// style and a backdrop no other song has.
    #[test]
    fn the_focus_songs_each_have_a_show_of_their_own() {
        let focus = [
            ("Thunderstruck", "AC/DC", "thunderstruck"),
            ("T.N.T.", "AC/DC", "tnt"),
            ("Hells Bells", "AC/DC", "hellsbells"),
            ("Eye of the Tiger", "Survivor", "eyeofthetiger"),
            ("Immigrant Song - Remaster", "Led Zeppelin", "immigrantsong"),
            ("Enter Sandman - Remastered 2021", "Metallica", "entersandman"),
            ("Seven Nation Army", "The White Stripes", "sevennationarmy"),
            ("Bohemian Rhapsody", "Queen", "bohemianrhapsody"),
            ("Welcome To The Jungle", "Guns N' Roses", "welcometothejungle"),
            ("Virtual Insanity", "Jamiroquai", "virtualinsanity"),
            ("Kickstart My Heart", "Mötley Crüe", "kickstartmyheart"),
            ("Money For Nothing - Remastered 1996", "Dire Straits", "moneyfornothing"),
            ("Take Me Out", "Franz Ferdinand", "takemeout"),
            ("Snowman", "Sia", "snowman"),
            ("My Way - 2008 Remastered", "Frank Sinatra", "myway"),
            ("I Was Made For Lovin' You", "KISS", "iwasmadeforlovinyou"),
        ];
        for (title, artist, show) in focus {
            assert_eq!(of(title, artist).map(|s| s.title), Some(show), "{title} by {artist}");
        }
        // (A live take or a feature keeps it; a cover by someone else does not get it.)
        assert_eq!(of("Thunderstruck (Live)", "AC/DC").map(|s| s.title), Some("thunderstruck"));
        assert!(of("Snowman", "Max Mustermann").is_none());
        // (No two songs share their own style or their backdrop.)
        let mut own: Vec<Kind> = SHOWS.iter().filter_map(|s| s.chorus.first()).map(|s| s.0).filter(|k| *k != Kind::World).collect();
        let mut behind: Vec<Backdrop> = SHOWS.iter().filter_map(|s| s.backdrop).collect();
        let (styles, backdrops) = (own.len(), behind.len());
        own.sort_by_key(|k| k.name());
        own.dedup();
        behind.sort_by_key(|b| format!("{b:?}"));
        behind.dedup();
        assert_eq!((own.len(), behind.len()), (styles, backdrops), "a style or a backdrop is shared");
        assert_eq!(backdrops, SHOWS.len() - 1, "only Fairy draws a world instead");
    }

    #[test]
    fn a_shows_lines_know_their_part_of_the_song() {
        use crate::party_styles::Part;
        let mut lines: Vec<&str> = VERSE.to_vec();
        lines.extend(CHORUS);
        lines.extend(CHORUS);
        let lyrics = song(&lines);
        let mut s = score(&lyrics, &Kind::turns(""), 1);
        stage(&mut s, &lyrics, of("Thunderstruck", "AC/DC").unwrap());
        assert!(s.phrases.iter().all(|p| p.chorus == (p.line >= 3)), "{:?}", s.phrases.iter().map(|p| (p.line, p.chorus)).collect::<Vec<_>>());
        assert_eq!(s.phrases[0].kind, Kind::Bolt);
        assert!(s.phrases.iter().any(|p| p.chorus && p.kind == Kind::Bolt));
        assert!(s.phrases.iter().any(|p| p.chorus && p.kind != Kind::Bolt));
        assert!(matches!(s.part(0.5), Part::Intro { left } if (left - 1.45).abs() < 0.05), "{:?}", s.part(0.5));
        assert_eq!(s.part(2.5), Part::Verse);
        assert_eq!(s.part(14.5), Part::Chorus);
        assert!(matches!(s.part(80.0), Part::Outro { since } if since > 30.0));
        // (A song of no words at all is all intro.)
        assert!(matches!(crate::party_styles::Score::default().part(3.0), Part::Intro { .. }));
    }

    #[test]
    fn the_chorus_is_what_comes_again_and_its_lines_keep_their_places() {
        let mut lines: Vec<&str> = VERSE.to_vec();
        lines.extend(CHORUS);
        lines.extend(["the second verse begins", "with other words"]);
        lines.extend(CHORUS);
        lines.push(CHORUS[2]);
        let lyrics = song(&lines);
        let found = parts(&sung_lines(&lyrics));
        let chorus: Vec<bool> = found.iter().map(|p| p.0).collect();
        assert_eq!(chorus, [false, false, false, true, true, true, false, false, true, true, true, true]);
        assert_eq!(found[8..12].iter().map(|p| p.1).collect::<Vec<_>>(), vec![0, 1, 2, 3], "the same words again are the next line");
        assert_eq!((found[2], found[6]), ((false, 2), (false, 0)), "a verse is counted from its start");
        // (Verses alone, never sung again, are counted from their start.)
        let alone = song(&["one small light", "two small lights", "three small lights"]);
        assert_eq!(parts(&sung_lines(&alone)), vec![(false, 0), (false, 1), (false, 2)]);
        assert!(parts(&[]).is_empty());
    }

    #[test]
    fn signature_effects_lead_the_verses_partial_choruses_and_title_refrains() {
        for show in SHOWS.iter().filter(|s| s.verse.len() > 1 && !s.backdrop.is_some_and(Backdrop::continuous)) {
            let lyrics = song(&[
                "first light", "over town", "windows open", "we look up",
                "come home", "stay close", "one more step", show.title,
                "last train", "stay close", "come home", "one last line",
            ]);
            let mut s = score(&lyrics, &Kind::turns(""), 1);
            stage(&mut s, &lyrics, show);
            let lead = show.verse[0].0;
            assert_eq!(s.phrases[3].kind, show.verse[1].0, "{}", show.title);
            for i in [0, 4, 7, 9, 10, 11] {
                assert_eq!(s.phrases[i].kind, lead, "{} at {i}", show.title);
            }
            assert!(s.phrases.iter().filter(|p| p.kind == lead).count() * 4 >= s.phrases.len() * 3);
        }
    }

    #[test]
    fn ace_of_spades_clears_the_hand_for_the_solo() {
        let mut lyrics = song(&["three chips", "black felt", "one more", "Ace of Spades!", "after the solo"]);
        lyrics.lines[3].words = vec![(14., 14.2), (14.2, 14.3), (14.3, 42.)];
        lyrics.lines[4].at = 42.;
        let mut s = score(&lyrics, &Kind::turns(""), 1);
        let original = s.words.clone();
        stage(&mut s, &lyrics, of("Ace of Spades", "Motörhead").unwrap());
        assert_eq!(s.words, original);
        assert!(s.phrases.iter().all(|p| p.kind == Kind::Deal));
        assert!(s.at(15.).is_some() && s.at(25.).is_none() && s.at(42.).is_some());
        assert_eq!(s.next(25.), Some(s.phrases[4].from));
    }

    #[test]
    fn fast_verses_keep_the_songs_own_readable_styles() {
        let mut lyrics = song(&["one quick word here"; 20]);
        for (i, l) in lyrics.lines.iter_mut().enumerate() {
            l.text = format!("one quick word {i}");
            l.words = (0..4).map(|w| (l.at + 0.12 * w as f32, l.at + 0.12 * (w + 1) as f32)).collect();
        }
        let base = score(&lyrics, &Kind::turns(""), 17);
        for song in crate::party_scenes::songs() {
            let mut s = base.clone();
            let show = &song.show;
            stage(&mut s, &lyrics, show);
            assert!(s.phrases.iter().all(|p| p.kind.calm()), "{}", show.title);
            assert!(s.phrases.windows(2).all(|p| p[0].kind != p[1].kind), "{}", show.title);
            let own = s.phrases.iter().filter(|p| show.verse.iter().chain(show.chorus).any(|s| s.0 == p.kind)).count();
            assert!(4 * own >= 3 * s.phrases.len(), "{}", show.title);
        }
    }

    #[test]
    fn scenes_and_genres_follow_the_mix_while_a_signature_keeps_its_line() {
        let lyrics = song(&[
            "One two three", "we cross the water, with enough words to fill several different phrases in one line",
            "\u{266a}", "Du und ich", "one step", "one more", "in the morning", "when we wake",
            "Du und ich", "one step", "one more", "good night", "and again", "at the end",
        ]);
        let shows = SHOWS.iter().chain(crate::party_scenes::songs().chain(&crate::party_genres::SONGS).map(|s| &s.show));
        for show in shows {
            let mut s = score(&lyrics, &Kind::turns(""), crate::party_styles::seed(show.title, show.artist));
            let groups = |s: &Score| s.phrases.chunk_by(|a, b| a.kind == b.kind).map(|g| g[0].first).collect::<Vec<_>>();
            let turns = groups(&s);
            assert!(s.phrases.len() > sung_lines(&lyrics).len());
            stage(&mut s, &lyrics, show);
            if matches!(show.backdrop, Some(Backdrop::Scene(_))) {
                assert_eq!(groups(&s), turns, "{}", show.title);
            } else if show.title == "fairy" {
                assert!(s.film && s.phrases.iter().all(|p| p.kind == Kind::World));
            } else {
                assert!(!s.film);
                assert!(s.phrases.windows(2).all(|p| p[0].line != p[1].line || p[0].kind == p[1].kind));
                assert!(s.phrases.iter().all(|p| show.verse.iter().chain(show.chorus).any(|s| s.0 == p.kind)), "{}", show.title);
            }
            assert_eq!((s.stage, s.exit, s.backdrop), (show.stage, show.exit, show.backdrop));
            assert!(s.phrases.iter().all(|p| p.letters.is_none() && !p.swapped));
        }
    }

    #[test]
    fn back_in_black_keeps_the_visor_in_view_on_every_turn() {
        let show = of("Back In Black (Live)", "AC/DC").unwrap();
        let lyrics = song(&["Watch the skyline", "A thousand lights below", "Into the night", "We take flight", "A little faster", "Into the night", "We take flight"]);
        for seed in 0..32 {
            let mut s = score(&lyrics, &Kind::turns(""), seed);
            stage(&mut s, &lyrics, show);
            assert_eq!(s.backdrop, Some(Backdrop::Helmet));
            assert!(s.phrases.iter().all(|p| matches!(p.kind, Kind::Visor | Kind::Repulsor)));
            assert!(s.phrases.iter().any(|p| p.kind == Kind::Repulsor));
            assert!(s.phrases.iter().any(|p| p.chorus));
        }
    }

    #[test]
    fn a_rock_show_keeps_quick_words_readable_and_its_backdrop() {
        let mut lyrics = song(&["the engine roars along the line", "and every wheel is turning", "the engine roars along the line", "and every wheel is turning"]);
        // (The second line rapped: a word every tenth of a second.)
        lyrics.lines[1].words = (0..5).map(|w| (6.0 + 0.1 * w as f32, 6.1 + 0.1 * w as f32)).collect();
        let show = of("Highway to Hell", "AC/DC").unwrap();
        let mut s = score(&lyrics, &Kind::turns(""), 1);
        stage(&mut s, &lyrics, show);
        assert_eq!(s.backdrop, Some(Backdrop::Inferno));
        assert!(s.phrases.iter().filter(|p| p.line == 1).all(|p| p.kind.calm()), "{:?}", s.phrases);
        assert!(s.phrases.iter().all(|p| p.letters.is_none()));
    }
}
