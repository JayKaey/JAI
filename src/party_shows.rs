//! Songs with a show of their own in the party lyrics: what each line is shown in, by the part of
//! the song it stands in, the colours of the whole song, and what stands behind its words. Nothing
//! of a song's words is kept here: the part a line stands in is read from the song itself (its
//! chorus is what comes again). A show comes first in automatic mode (`party_style` ""): a
//! style or colours Sir chose himself are his.

use crate::lyric_source::{Line, Lyrics};
use crate::party_styles::{hurried, sung_lines, Air, Backdrop, Exit, Kind, Look, Place, Score, Stage, Type, CALM};

/// What a line is shown in: a style, and where in the world of blocks (`Kind::World`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot(pub Kind, pub Option<Place>);

/// A song's own show: which song (its title and words of its artist, as `squash` leaves them), its
/// colours, what the lines of its verses and of its chorus are shown in (the first, the second, …
/// of each, then round again), its last line, what stands behind all of it, and where the world
/// of blocks is while nothing is sung, where on the screen its words stand and how a
/// phrase of it goes.
pub struct Show {
    pub title: &'static str,
    pub artist: &'static str,
    pub look: Option<Look>,
    pub verse: &'static [Shot],
    pub chorus: &'static [Shot],
    pub last: Option<Shot>,
    pub backdrop: Option<Backdrop>,
    pub between: Option<Place>,
    pub stage: Stage,
    pub exit: Exit,
}

const fn world(place: Place) -> Shot {
    Shot(Kind::World, Some(place))
}

/// A line in `kind`.
pub(crate) const fn style(kind: Kind) -> Shot {
    Shot(kind, None)
}

/// A song with a style of its own: every line of it in that style alone (a style shared with
/// other songs made them look alike), over its own backdrop, in its own colours, each phrase
/// going its own way.
macro_rules! own {
    ($title:literal, $artist:literal, $look:ident, $own:ident, $backdrop:ident, $exit:ident) => {
        own!($title, $artist, $look, $own, $backdrop, $exit, Whole)
    };
    ($title:literal, $artist:literal, $look:ident, $own:ident, $backdrop:ident, $exit:ident, $stage:ident) => {
        Show {
            title: $title,
            artist: $artist,
            look: Some($look),
            verse: &[style(Kind::$own)],
            chorus: &[style(Kind::$own)],
            last: Some(style(Kind::$own)),
            backdrop: Some(Backdrop::$backdrop),
            between: None,
            stage: Stage::$stage,
            exit: Exit::$exit,
        }
    };
}

/// Every show: Fairy in the world of blocks, after the owner's video (2026-12-17), five rock songs
/// with a style of their own, sixteen more from Sir's Focus playlist (2026-12-19), each with its
/// own style, backdrop and colours, and three made over from the scene kit (2026-12-20): a
/// marquee in an arena, a comic over the rooftops, a film's end credits.
pub const SHOWS: [Show; 25] = [
    Show {
        title: "fairy",
        artist: "johnmichaelhowell",
        look: None,
        // (The chorus is the video's shots, line by line; the verses tell the tale round it, the
        // one after the chorus what came later; the last line is the video's own.)
        verse: &[world(Place::Wander), world(Place::Sight), world(Place::Design), world(Place::Dream), world(Place::Charm), world(Place::Magic)],
        chorus: &[
            world(Place::Higher),
            world(Place::Fall),
            world(Place::Fairy),
            world(Place::Book),
            world(Place::Spell),
            world(Place::Daring),
            world(Place::Took),
            world(Place::Real),
            // (Its tag is sung twice after the first chorus, three times after the second.)
            world(Place::Hum),
            world(Place::Hum),
            world(Place::Hum),
        ],
        last: Some(world(Place::Real)),
        backdrop: None,
        between: Some(Place::Real),
        stage: Stage::Whole,
        exit: Exit::Any,
    },
    own!("highwaytohell", "acdc", FIRE, Forge, Inferno, Drop, Left),
    Show {
        title: "backinblack",
        artist: "acdc",
        // (Inside an iron suit's helmet: the verses on its visor, the chorus in red and gold.)
        look: Some(IRON),
        verse: &[style(Kind::Visor)],
        chorus: &[style(Kind::Repulsor)],
        last: Some(style(Kind::Repulsor)),
        backdrop: Some(Backdrop::Helmet),
        between: None,
        stage: Stage::Whole,
        exit: Exit::Fade,
    },
    own!("paintitblack", "rollingstones", PAINTED, Brushwork, Paint, Back),
    own!("babyonemoretime", "tenaciousd", PINK_ROCK, Pow, Stage, Closer),
    own!("aceofspades", "motorhead", CARDS, Deal, Table, Slide),
    own!("thunderstruck", "acdc", STORM, Bolt, Storm, Closer),
    own!("tnt", "acdc", DYNAMITE, Fuse, Blast, Drop),
    own!("hellsbells", "acdc", BRONZE, Toll, Belfry, Back, Left),
    own!("eyeofthetiger", "survivor", TIGER, Claw, Ring, Slide),
    own!("immigrantsong", "ledzeppelin", NORTH, Runes, Aurora, Slide),
    own!("entersandman", "metallica", NIGHTMARE, Sand, Night, Fade),
    own!("sevennationarmy", "whitestripes", TRICOLOUR, March, Stripes, Slide),
    own!("bohemianrhapsody", "queen", OPERA, Aria, Theatre, Back),
    own!("welcometothejungle", "gunsnroses", JUNGLE, Vines, Jungle, Drop),
    own!("virtualinsanity", "jamiroquai", WHITE_ROOM, Floor, Room, Slide),
    own!("kickstartmyheart", "motleycrue", REDLINE, Pulse, Speed, Closer),
    own!("moneyfornothing", "direstraits", WIREFRAME, Polygon, Grid, Back),
    own!("takemeout", "franzferdinand", AGITPROP, Diagonal, Agitprop, Slide),
    own!("snowman", "sia", FROST, Frost, Snowfall, Fade),
    own!("myway", "franksinatra", LOUNGE, Spotlight, Lounge, Fade),
    own!("iwasmadeforlovinyou", "kiss", DISCO, Mirrorball, Dancefloor, Back),
    // (A marquee's capitals in an arena, backstage in the verses, under the spotlights in the
    // chorus; a comic over a city's rooftops at dusk; a film's end credits between black bars.)
    own!("jukeboxhero", "foreigner", JUKEBOX, Marquee, Jukebox, Fade),
    own!("loser", "tameimpala", WEB, Comic, Rooftops, Slide),
    own!("whativedone", "linkinpark", CREDITS, Credits, Cinema, Fade, Cinema),
];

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
/// A stage's gold and crimson velvet.
const OPERA: Look = Look {
    sung: [0xFF, 0xE2, 0x9A],
    past: [0xD0, 0x24, 0x34],
    next: [0x6A, 0x18, 0x22],
    mark: [0xB0, 0x14, 0x24],
    on_mark: [0xFF, 0xF0, 0xD0],
    depth: [0x5A, 0x08, 0x12],
    glow: [[0xC8, 0x1A, 0x2A], [0xFF, 0xC8, 0x60], [0x60, 0x10, 0x18]],
    ground: [0x05, 0x01, 0x02],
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
/// The cyan and white of the first computer pictures on a deep blue, with the thin green of a
/// phosphor screen.
const WIREFRAME: Look = Look {
    sung: [0x40, 0xF0, 0xFF],
    past: [0xE8, 0xF4, 0xFF],
    next: [0x3A, 0x7C, 0xC0],
    mark: [0x50, 0xFF, 0x90],
    on_mark: [0x02, 0x06, 0x1C],
    depth: [0x24, 0x44, 0xB0],
    glow: [[0x30, 0xD0, 0xFF], [0xC8, 0xE4, 0xFF], [0x40, 0xFF, 0x80]],
    ground: [0x02, 0x08, 0x26],
    air: Air::Edge,
    letters: Type::Wide,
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
        other => other,
    }).filter(char::is_ascii_alphanumeric).collect()
}

/// The show of this song, if it has one (handcrafted or lit): its title without
/// what follows it (" - Remaster", "(feat. …)", "[Live]"), its artist holding the show's.
pub fn of(title: &str, artist: &str) -> Option<&'static Show> {
    let title = squash(title.split(" - ").next().unwrap_or(title).split(['(', '[']).next().unwrap_or(title));
    let artist = squash(artist);
    SHOWS.iter().chain(crate::party_scenes::songs().map(|song| &song.show)).find(|show| show.title == title && artist.contains(show.artist))
}

/// Choose once per track. A recording supplies its opening pair, the genre the other layouts.
/// A handmade show keeps its own sequence.
pub fn presets(show: Option<&Show>, title: &str, lyrics: &Lyrics, seed: u64, previous: Option<Kind>) -> Vec<Kind> {
    use Kind::*;
    let mut order = Vec::new();
    let mut genre = show;
    if let Some(record) = show.filter(|s| !s.artist.is_empty()) {
        if !matches!(record.backdrop, Some(Backdrop::Scene(_))) {
            return vec![record.verse[0].0];
        }
        order.extend(record.verse.iter().map(|s| s.0));
        if order.first().copied() == previous {
            order.rotate_left(1);
        }
        genre = crate::party_genres::show(title, record.artist, Some(lyrics));
    }
    let title = title.to_lowercase();
    let quiet = ["acoustic", "unplugged", "lullaby", "ballad", "piano", "akustik", "reprise"].iter().any(|s| title.contains(s));
    let mut choices = if quiet {
        vec![Glide, Reel, FollowFocus, Highlighter, Iris]
    } else {
        genre.map_or_else(|| Kind::verse().collect(), |s| s.verse.iter().map(|k| k.0).collect())
    };
    let fast = lyrics.lines.iter().filter(|l| l.words.len() >= 4).take(12)
        .filter(|l| l.words.windows(4).any(|w| w[3].0 - w[0].0 < 0.66)).count() >= 3;
    if fast {
        choices.retain(|k| CALM.contains(k));
    }
    if order.is_empty() {
        let mut opening: Vec<_> = choices.iter().copied().filter(|k| Some(*k) != previous).collect();
        if opening.is_empty() {
            opening.extend(Kind::verse().filter(|k| Some(*k) != previous && CALM.contains(k)));
        }
        order.push(opening[seed as usize % opening.len()]);
    }
    // Keep at least two verse and two chorus looks even for a sparse genre or rapid singing.
    for mut pool in [choices, Kind::verse().filter(|k| !fast || CALM.contains(k)).collect()] {
        pool.retain(|k| !order.contains(k));
        while !pool.is_empty() && order.len() < 8 {
            let i = seed.rotate_right(7 * order.len() as u32) as usize % pool.len();
            order.push(pool.swap_remove(i));
        }
        if order.len() >= 5 {
            break;
        }
    }
    order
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

/// Group whole sung lines, independent of word timing and of how many phrases fit on screen.
/// The chorus has its own pair and starts the same way each time it returns.
pub fn rotate(score: &mut Score, lyrics: &Lyrics, show: Option<&Show>, order: &[Kind], seed: u64) {
    if let Some(show) = show {
        score.backdrop = show.backdrop;
        score.exit = show.exit;
    }
    let parts = parts(&sung_lines(lyrics));
    let mut verse = order.to_vec();
    let mut chorus = Vec::new();
    if order.len() >= 4 && parts.windows(2).any(|p| p[0].0 != p[1].0) {
        chorus.push(verse.remove(usize::from(!parts[0].0)));
        chorus.push(verse.pop().unwrap());
    }
    let mut lines = Vec::with_capacity(parts.len());
    let mut verse_turn = 0;
    for section in parts.chunk_by(|a, b| a.0 == b.0) {
        let mut chorus_turn = 0;
        let (looks, turn) = if section[0].0 && !chorus.is_empty() {
            (&chorus, &mut chorus_turn)
        } else {
            (&verse, &mut verse_turn)
        };
        let mut left = section.len();
        while left > 0 {
            // Avoid leaving a single trailing line. A short isolated section keeps its boundary.
            let count = match left {
                4 if parts.len() == 4 => 2,
                1..=4 => left,
                _ => 2 + seed.rotate_right(11 * *turn as u32) as usize % (left - 3).min(3),
            };
            lines.extend(std::iter::repeat_n(looks[*turn % looks.len()], count));
            *turn += 1;
            left -= count;
        }
    }
    for p in &mut score.phrases {
        (p.kind, p.chorus, p.letters, p.swapped) = (lines[p.line], parts[p.line].0, None, false);
    }
}

/// Shows `score` (the song `lyrics`) as `show` has it.
pub fn stage(score: &mut Score, lyrics: &Lyrics, show: &Show) {
    if matches!(show.backdrop, Some(Backdrop::Scene(_))) {
        let seed = crate::party_styles::seed(show.title, show.artist);
        let order = presets(Some(show), show.title, lyrics, seed, None);
        rotate(score, lyrics, Some(show), &order, seed);
        return;
    }
    let lines = sung_lines(lyrics);
    let parts = parts(&lines);
    let shot = |line: usize| -> Shot {
        let (chorus, k) = parts[line];
        let list = if chorus && !show.chorus.is_empty() || show.verse.is_empty() { show.chorus } else { show.verse };
        show.last.filter(|_| line + 1 == lines.len()).or_else(|| list.get(k % list.len().max(1)).copied()).unwrap_or(Shot(Kind::Reel, None))
    };
    // (Words sung quickly get a style in which each can still be read.)
    const STEADY: [Kind; 4] = [Kind::Slant, Kind::Flex, Kind::Hinge, Kind::Poster];
    for p in &mut score.phrases {
        let Shot(mut kind, place) = shot(p.line);
        let starts: Vec<f32> = score.words[p.first..p.first + p.n].iter().map(|w| w.from).collect();
        if kind != Kind::World && !CALM.contains(&kind) && hurried(&starts) {
            kind = STEADY[p.line % STEADY.len()];
        }
        (p.kind, p.place, p.letters, p.swapped, p.chorus) = (kind, place, None, false, parts[p.line].0);
    }
    (score.backdrop, score.between, score.stage, score.exit) = (show.backdrop, show.between, show.stage, show.exit);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::party_styles::score;

    /// A song of these lines, one every four seconds, its own words made up.
    fn song(lines: &[&str]) -> Lyrics {
        Lyrics { lines: lines.iter().enumerate().map(|(i, text)| Line { syllables: Vec::new(), at: 2.0 + 4.0 * i as f32, text: text.to_string(), words: Vec::new() }).collect(), source: "test".into(), placed: true }
    }

    const VERSE: [&str; 3] = ["the lantern sways above the gate", "a river hums beneath the stones", "we count the windows one by one"];
    const CHORUS: [&str; 3] = ["oh paper moon", "hold the silver line", "and never let it go"];

    #[test]
    fn adjacent_recordings_and_fast_or_quiet_songs_get_different_presets() {
        let mut lyrics = song(&["one two three four", "five six seven eight", "two three four five"]);
        let mut available = std::collections::HashSet::new();
        for s in crate::party_scenes::songs() {
            let first = presets(Some(&s.show), "", &lyrics, 8, None)[0];
            assert_eq!(first, s.show.verse[0].0);
            for other in crate::party_scenes::songs() {
                let next = presets(Some(&other.show), "", &lyrics, 8, Some(first))[0];
                assert_ne!(first, next, "{} then {}", s.show.title, other.show.title);
            }
        }
        for seed in 0..31 {
            available.insert(presets(None, "", &lyrics, seed, None)[0]);
            let kind = presets(None, "Acoustic", &lyrics, seed, Some(Kind::Reel))[0];
            assert!(matches!(kind, Kind::Glide | Kind::FollowFocus | Kind::Highlighter | Kind::Iris));
        }
        assert_eq!(available, Kind::verse().collect());
        for l in &mut lyrics.lines {
            l.words = (0..4).map(|i| (l.at + 0.1 * i as f32, l.at + 0.1 * (i + 1) as f32)).collect();
        }
        let mut genres = std::collections::HashSet::new();
        for s in &crate::party_genres::SONGS {
            genres.extend(s.show.verse.iter().map(|k| k.0));
            for previous in Kind::verse() {
                let k = presets(Some(&s.show), "", &lyrics, 1, Some(previous))[0];
                assert!(CALM.contains(&k) && k != previous && s.show.verse.iter().any(|shot| shot.0 == k));
            }
        }
        assert_eq!(genres, available);
    }

    #[test]
    fn automatic_changes_every_two_to_four_whole_lines_and_reserves_the_chorus() {
        let mut lines = VERSE.to_vec();
        lines.extend(CHORUS);
        lines.extend(["this line is long enough to take more than one whole screen of words", "a different turn"]);
        lines.extend(CHORUS);
        let lyrics = song(&lines);
        let shows = crate::party_scenes::songs().chain(&crate::party_genres::SONGS).map(|s| Some(&s.show));
        for show in shows.chain([None]) {
            let order = presets(show, "", &lyrics, 7, None);
            assert!(order.len() >= 5 && order.iter().all(|k| k.is_verse()));
            let mut s = score(&lyrics, &order[..1], 7);
            rotate(&mut s, &lyrics, show, &order, 7);
            let expected = [order[0], order[1], order[2], order[1]];
            assert!(s.phrases.iter().filter(|p| p.line == 6).count() >= 2);
            for p in &s.phrases {
                let group = match p.line { 0..=2 => 0, 3..=5 => 1, 6..=7 => 2, _ => 3 };
                assert_eq!((p.kind, p.chorus), (expected[group], group % 2 == 1));
            }
        }
        for show in &SHOWS {
            assert_eq!(presets(Some(show), "", &lyrics, 7, None), [show.verse[0].0]);
        }
    }

    #[test]
    fn automatic_handles_short_songs_long_verses_and_a_chorus_first() {
        let words: Vec<_> = (0..32).map(|i| format!("line {i}")).collect();
        let lines: Vec<_> = words.iter().map(String::as_str).collect();
        for n in 0..=lines.len() {
            let lyrics = song(&lines[..n]);
            let order = presets(None, "", &lyrics, n as u64, None);
            let mut s = score(&lyrics, &order[..1], 9);
            rotate(&mut s, &lyrics, None, &order, n as u64);
            let groups: Vec<_> = s.phrases.chunk_by(|a, b| a.kind == b.kind).collect();
            assert!(groups.iter().all(|g| n < 2 || (2..=4).contains(&g.len())), "{n}");
            assert!(n < 4 || groups.len() >= 2);
        }
        let lyrics = song(&[CHORUS[0], CHORUS[1], VERSE[0], VERSE[1], CHORUS[0], CHORUS[1]]);
        let order = presets(None, "", &lyrics, 7, None);
        let mut s = score(&lyrics, &order[..1], 7);
        rotate(&mut s, &lyrics, None, &order, 7);
        assert_eq!(s.phrases.iter().map(|p| p.kind).collect::<Vec<_>>(), [order[0], order[0], order[1], order[1], order[0], order[0]]);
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
        assert_eq!(backdrops, 24);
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
        assert!(s.phrases.iter().filter(|p| p.chorus).all(|p| p.kind == Kind::Bolt));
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
    fn fairy_is_the_videos_film_line_by_line() {
        let mut lines: Vec<&str> = VERSE.to_vec();
        lines.extend(CHORUS);
        lines.extend(CHORUS);
        let lyrics = song(&lines);
        let show = of("Fairy", "John Michael Howell").unwrap();
        let mut s = score(&lyrics, &Kind::turns(""), 1);
        stage(&mut s, &lyrics, show);
        assert!(s.phrases.iter().all(|p| p.kind == Kind::World && p.place.is_some()), "every line in the world of blocks");
        let place = |line: usize| s.phrases.iter().find(|p| p.line == line).and_then(|p| p.place);
        assert_eq!((place(0), place(3), place(4)), (Some(Place::Wander), Some(Place::Higher), Some(Place::Fall)));
        assert_eq!(place(6), Some(Place::Higher), "the chorus again begins where it began");
        assert_eq!(place(8), Some(Place::Real), "the song's last line");
        assert_eq!(s.between, Some(Place::Real));
        assert_eq!((Place::Wander.later(), Place::Fall.later()), (Place::Years, Place::Fall), "a later verse tells what came later");
        // (A chorus of ten lines whose tag comes twice, then the chorus with its tag three times.)
        let chorus = ["oh paper moon", "hold the silver line", "and never let it go", "the river knows", "the lantern sways", "we count the stars", "a bell above", "the stones remember", "only a dream", "only a dream"];
        let mut lines: Vec<&str> = VERSE.to_vec();
        lines.extend(chorus);
        lines.extend(["the lamp burns low", "a road runs on", "the fire is warm"]);
        lines.extend(chorus);
        lines.extend(["only a dream", "and the gate is open"]);
        let lyrics = song(&lines);
        let mut s = score(&lyrics, &Kind::turns(""), 1);
        stage(&mut s, &lyrics, show);
        let place = |line: usize| s.phrases.iter().find(|p| p.line == line).and_then(|p| p.place);
        assert!([11, 12, 24, 25, 26].iter().all(|l| place(*l) == Some(Place::Hum)), "every time the tag is sung: {:?}", (0..28).map(place).collect::<Vec<_>>());
        assert_eq!((place(16), place(27)), (Some(Place::Higher), Some(Place::Real)));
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
        assert!(s.phrases.iter().filter(|p| p.line == 1).all(|p| CALM.contains(&p.kind)), "{:?}", s.phrases);
        assert!(s.phrases.iter().all(|p| p.place.is_none() && p.letters.is_none()));
    }
}
