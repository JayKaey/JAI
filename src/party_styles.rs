//! What a song shows as party lyrics: its words in short phrases with the time of each
//! (`score`), the style each phrase is shown in (`Kind`: one Sir pinned, or several in turn,
//! changing every two to four lines), the symbol beside a word and what it does (`Act`), the colours
//! (`Look`). `gui_party_styles` draws it.

use crate::lyric_source::{Line, Lyrics};
use std::collections::HashMap;
use std::sync::LazyLock;

/// How the words come, stand and go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A column running through the middle, each word swelling as it passes.
    Reel,
    /// The sung word large and low, the two before it above, all through a lens.
    FisheyeVisual,
    /// The sung word in the middle, the one before it and the one to come small above and below.
    Ship,
    /// The words on a globe that turns to each of them, some filling it.
    Fisheye,
    /// The words stacked on a pole that turns: each comes facing Sir and leaves turned about.
    Torque,
    /// Two words from edge to edge, a new composition each time.
    Warp,
    /// The words pile up in a column, the newest largest at the bottom.
    Visual,
    /// Thick letters, cast down to the right in two colours; the last words in a line above.
    Prism,
    /// The word leaves its outlines along the way it came.
    Echo,
    /// The word on a label whose ends bow, both springing into place.
    Elastic,
    /// The word slides into a thin frame, the last ones wander off.
    Scatter,
    /// The word in a pill that came as a box, a round key beside it.
    Portal,
    /// The words fly at Sir out of the distance and past him.
    Rush,
    /// A word as large as the screen, its letters unsteady, or a wall of panels.
    Mosaic,
    /// Narrow capitals that fly in and lean against one another.
    Slant,
    /// Very heavy words that knock into place.
    Recoil,
    /// Words on a screen of lamps, along an arch or about an eye.
    Constellation,
    /// A page that is another at every word, the sung one marked.
    Clippings,
    /// A message being written, its answer, words out of the dark.
    Storyboard,
    /// The line before, light and pale, gives way to the heavy one that comes.
    Glide,
    /// The words typed as a line of code, the lines before it above.
    Script,
    /// Tall capitals of silver on black, then black on white.
    SilverType,
    /// Words about the rim of a fine gold ring.
    Iris,
    /// Heavy wide letters that lean as they come, a wave running through them.
    Flex,
    /// A huge word with a deep shadow, the small ones on labels across it.
    Broadside,
    /// A layout larger than the screen, the eye going from word to word.
    Stomp,
    /// A page written from the left, the eye following the newest word.
    FollowFocus,
    /// Heavy capitals on two walls that meet at an edge.
    Hinge,
    /// The sung word picked out in a box, as in a program that sets type.
    Typeset,
    /// A printed page, a marker running along the sung words.
    Highlighter,
    /// A cut to another picture at every word.
    Cutscene,
    /// The phrase on a ring that turns about a small sun.
    Orbit,
    /// Rings of the phrase that rush at Sir, the sung word in their middle.
    Tunnel,
    /// The words run along a spiral into its middle.
    Spiral,
    /// The word mirrored round and round.
    Kaleidoscope,
    /// A wall of rows that run past one another, the sung one lit.
    Ticker,
    /// Bands of tape across the screen, the words on the broad one.
    Ribbons,
    /// The whole phrase as a poster, every line as wide as the others.
    Poster,
    /// Every word a sticker slapped on beside the last ones.
    Stickers,
    /// Letters of solid block that fall onto a floor which mirrors them.
    Blocks,
    /// A box that turns another side to Sir with every word.
    Tumble,
    /// The sea rises through the letters as the word is sung.
    Tide,
    /// The word gathers out of dust and blows away.
    Stardust,
    /// The letters hang on strings and swing.
    Swing,
    /// Tubes of light on a wall over a wet street.
    NeonSign,
    /// The letters stand as high as the music is loud.
    Equaliser,
    /// A world of blocks, a place of its own for each line, the words built in it as they are sung.
    World,
    /// Each word struck white-hot into iron that cools and cracks, sparks flying (Highway to Hell's).
    Forge,
    /// The line in black lacquer rimmed in gold, the word sung in gold.
    Vinyl,
    /// Each word painted on in colour, then painted over in black (Paint It, Black's).
    Brushwork,
    /// Every word a punch in a comic: a burst, its dots, lines of speed (...Baby One More Time's).
    Pow,
    /// Every word on a playing card, dealt face down and turned over as it is sung (Ace of Spades').
    Deal,
    /// Heavy chrome capitals that slam down on the beat, sparks flying, the sung one white-hot.
    Slam,
    /// Each word struck by a forked bolt from above, white, then electric blue (Thunderstruck's).
    Bolt,
    /// A burning fuse runs along the line and each word goes off as it reaches it (T.N.T.'s).
    Fuse,
    /// The words cast on the rim of a great bell that swings and rings with each (Hells Bells').
    Toll,
    /// Three claw marks tear the dark open and the word burns through them (Eye of the Tiger's).
    Claw,
    /// Each word cut into ice stroke by stroke, frost in its cuts (Immigrant Song's).
    Runes,
    /// The words pour together out of falling sand and crumble away (Enter Sandman's).
    Sand,
    /// The words stamped down one to a beat, marching across in red, white and black (Seven Nation
    /// Army's).
    March,
    /// Gilded capitals rising from the footlights under a proscenium (Bohemian Rhapsody's).
    Aria,
    /// The words grow out of vines that curl in from the edges and flower (Welcome to the Jungle's).
    Vines,
    /// The words keep their place while the floor slides away under them (Virtual Insanity's).
    Floor,
    /// The words ride a heartbeat's trace and jump with each beat (Kickstart My Heart's).
    Pulse,
    /// Wireframe letters of early computer pictures that turn into place and fill (Money for
    /// Nothing's).
    Polygon,
    /// Narrow capitals along steep diagonals on bars of red, as on a poster of the twenties (Take
    /// Me Out's).
    Diagonal,
    /// Frost grows across each word as it is sung, and it melts as it goes (Snowman's).
    Frost,
    /// A crooner's words in one warm spotlight on a dark stage (My Way's).
    Spotlight,
    /// The words tiled in mirrors that flash as the ball's light sweeps over them (I Was Made for
    /// Lovin' You's).
    Mirrorball,
    /// The line projected on an iron suit's visor, a reticle locking onto each word as it is sung
    /// (Back In Black's verses).
    Visor,
    /// Red and gold capitals slammed down by a repulsor's blast, a ring of its light round each
    /// (Back In Black's chorus).
    Repulsor,
    /// A marquee's capitals lit in warm tungsten under the spotlights of an arena (Juke Box
    /// Hero's).
    Marquee,
    /// Condensed comic lettering in narrative captions, and inked words of impact whose red and
    /// blue are printed a hair apart (Loser's).
    Comic,
    /// Title cards in wide-spaced capitals that cut to the end credits in the chorus (What I've
    /// Done's).
    Credits,
}

/// Every style, by the name Sir says it by.
const NAMES: [(Kind, &str); 74] = [
    (Kind::Reel, "Reel"),
    (Kind::FisheyeVisual, "Fisheye Visual"),
    (Kind::Ship, "Ship"),
    (Kind::Fisheye, "Fisheye"),
    (Kind::Torque, "Torque"),
    (Kind::Warp, "Warp"),
    (Kind::Visual, "Visual"),
    (Kind::Prism, "Prism"),
    (Kind::Echo, "Echo"),
    (Kind::Elastic, "Elastic"),
    (Kind::Scatter, "Scatter"),
    (Kind::Portal, "Portal"),
    (Kind::Rush, "Rush"),
    (Kind::Mosaic, "Mosaic"),
    (Kind::Slant, "Slant"),
    (Kind::Recoil, "Recoil"),
    (Kind::Constellation, "Constellation"),
    (Kind::Clippings, "Clippings"),
    (Kind::Storyboard, "Storyboard"),
    (Kind::Glide, "Glide"),
    (Kind::Script, "Script"),
    (Kind::SilverType, "Silver Type"),
    (Kind::Iris, "Iris"),
    (Kind::Flex, "Flex"),
    (Kind::Broadside, "Broadside"),
    (Kind::Stomp, "Stomp"),
    (Kind::FollowFocus, "Follow Focus"),
    (Kind::Hinge, "Hinge"),
    (Kind::Typeset, "Typeset"),
    (Kind::Highlighter, "Highlighter"),
    (Kind::Cutscene, "Cutscene"),
    (Kind::Orbit, "Orbit"),
    (Kind::Tunnel, "Tunnel"),
    (Kind::Spiral, "Spiral"),
    (Kind::Kaleidoscope, "Kaleidoscope"),
    (Kind::Ticker, "Ticker"),
    (Kind::Ribbons, "Ribbons"),
    (Kind::Poster, "Poster"),
    (Kind::Stickers, "Stickers"),
    (Kind::Blocks, "Blocks"),
    (Kind::Tumble, "Tumble"),
    (Kind::Tide, "Tide"),
    (Kind::Stardust, "Stardust"),
    (Kind::Swing, "Swing"),
    (Kind::NeonSign, "Neon Sign"),
    (Kind::Equaliser, "Equaliser"),
    (Kind::World, "Block World"),
    (Kind::Forge, "Forge"),
    (Kind::Vinyl, "Vinyl"),
    (Kind::Brushwork, "Brushwork"),
    (Kind::Pow, "Pow"),
    (Kind::Deal, "Deal"),
    (Kind::Slam, "Slam"),
    (Kind::Bolt, "Bolt"),
    (Kind::Fuse, "Fuse"),
    (Kind::Toll, "Toll"),
    (Kind::Claw, "Claw"),
    (Kind::Runes, "Runes"),
    (Kind::Sand, "Sand"),
    (Kind::March, "March"),
    (Kind::Aria, "Aria"),
    (Kind::Vines, "Vines"),
    (Kind::Floor, "Floor"),
    (Kind::Pulse, "Pulse"),
    (Kind::Polygon, "Polygon"),
    (Kind::Diagonal, "Diagonal"),
    (Kind::Frost, "Frost"),
    (Kind::Spotlight, "Spotlight"),
    (Kind::Mirrorball, "Mirror Ball"),
    (Kind::Visor, "Visor"),
    (Kind::Repulsor, "Repulsor"),
    (Kind::Marquee, "Marquee"),
    (Kind::Comic, "Comic"),
    (Kind::Credits, "Credits"),
];

/// What Sir keeps to see every style in turn, or only those made for the glow.
pub const EVERY: &str = "Every style";
pub const GLOWING: &str = "Glow styles";

/// The styles made for the glow: where Sir has chosen nothing, every other turn is one of them.
pub const GLOW: [Kind; 6] = [Kind::Reel, Kind::FisheyeVisual, Kind::Ship, Kind::Fisheye, Kind::Torque, Kind::Visual];

/// The others that come up then: those that are read across a room. None of them stands its
/// words on a label, a plate, a pill or tape, and none rushes rings at Sir (Sir, 2026-12-20: such
/// a box looked pasted onto the scene); those come only where Sir chooses them by name.
const OTHERS: [Kind; 18] = [
    Kind::Prism, Kind::Echo, Kind::Rush, Kind::Slant, Kind::Recoil, Kind::Glide, Kind::Flex, Kind::Stomp, Kind::Hinge, Kind::Spiral, Kind::Ticker, Kind::Poster, Kind::Blocks,
    Kind::Tide, Kind::Stardust, Kind::Swing, Kind::NeonSign, Kind::Highlighter,
];

/// The styles that stand their words in a box, on a plate, a card, a label or tape, or rush rings
/// or bars at Sir: no show, no scene and no mix wears one, only Sir where he chooses it by name.
#[cfg(test)]
pub(crate) const BOXED: [Kind; 17] = [
    Kind::Warp, Kind::Elastic, Kind::Scatter, Kind::Portal, Kind::Mosaic, Kind::Clippings, Kind::Storyboard, Kind::Broadside, Kind::Typeset, Kind::Cutscene, Kind::Ribbons,
    Kind::Stickers, Kind::Tumble, Kind::Kaleidoscope, Kind::Tunnel, Kind::Iris, Kind::Equaliser,
];

/// Those in which the line stands while its words come: what is sung quickly can be read in them.
/// (Where a word stands alone or the eye flies from one to the next, quick ones were a flicker
/// that never came to rest: Sir, 2026-12-17.)
pub(crate) const CALM: [Kind; 40] = [
    Kind::Reel, Kind::Slant, Kind::Constellation, Kind::Clippings, Kind::Storyboard, Kind::Glide, Kind::Script, Kind::Flex, Kind::FollowFocus, Kind::Hinge, Kind::Highlighter, Kind::Poster, Kind::Stickers,
    Kind::Forge, Kind::Vinyl, Kind::Brushwork, Kind::Pow, Kind::Deal, Kind::Slam, Kind::Bolt, Kind::Fuse, Kind::Toll, Kind::Claw, Kind::Runes, Kind::Sand, Kind::March, Kind::Aria, Kind::Vines,
    Kind::Floor, Kind::Pulse, Kind::Polygon, Kind::Diagonal, Kind::Frost, Kind::Spotlight, Kind::Mirrorball, Kind::Visor, Kind::Repulsor, Kind::Marquee, Kind::Comic, Kind::Credits,
];

impl Kind {
    pub fn all() -> impl Iterator<Item = Kind> {
        NAMES.iter().map(|(kind, _)| *kind)
    }

    /// Its name, as Sir says it and as it is kept.
    pub fn name(self) -> &'static str {
        NAMES.iter().find(|(kind, _)| *kind == self).map_or("", |(_, name)| name)
    }

    /// The styles that take turns where Sir keeps `style`: a pack of cards, some in it twice.
    pub fn turns(style: &str) -> Vec<Kind> {
        match Kind::named(style) {
            Some(kind) => vec![kind],
            None if style == EVERY => Kind::all().collect(),
            None if style == GLOWING => GLOW.to_vec(),
            None => GLOW.into_iter().cycle().take(OTHERS.len()).chain(OTHERS).collect(),
        }
    }

    /// The style of that name, as it is written or as Whisper hears it ("fish eye", "real",
    /// "neon signs").
    pub fn named(name: &str) -> Option<Kind> {
        let plain = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>().trim_end_matches('s').to_string();
        let said = plain(name);
        let said = match said.as_str() {
            "real" => "reel",
            "talk" | "tork" | "torc" | "torch" => "torque",
            "wrap" | "warped" => "warp",
            "prison" => "prism",
            "stump" => "stomp",
            "equalizer" => "equaliser",
            "kaleidoskop" | "collidoscope" => "kaleidoscope",
            "tied" => "tide",
            "leuchtschild" | "neonschild" => "neonsign",
            "minecraft" | "mindcraft" | "blockwelt" | "klotzwelt" => "blockworld",
            other => other,
        };
        NAMES.iter().find(|(_, name)| plain(name) == said).map(|(kind, _)| *kind)
    }
}

/// How the light at the edges looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Air {
    /// Deep, in strong film grain, a bright hairline at the very edge.
    Grain,
    /// Soft and slow to fade, a little grain, no line.
    Haze,
    /// Wide, smooth, without grain.
    Clear,
    /// A thin bright line and little more, on pure black.
    Edge,
    /// None: the ground alone.
    Plain,
}

/// What the words are set in: a grotesque with a stroke round its letters, the same without, a
/// serif with it, a wide geometric face; and what the styles in turn put on besides: narrow
/// capitals, a fat slanted one of the seventies, a marker's, a brush's, a shop sign's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Heavy,
    Bold,
    Serif,
    Wide,
    Narrow,
    Retro,
    Marker,
    Brush,
    Sign,
}

pub type Rgb = [u8; 3];

/// A song's colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The word being sung.
    pub sung: Rgb,
    /// Those before it, and the one to come.
    pub past: Rgb,
    pub next: Rgb,
    /// A label behind a word, or a word that fills the screen; the words on a label; the depth
    /// of a word that has one.
    pub mark: Rgb,
    pub on_mark: Rgb,
    pub depth: Rgb,
    /// The three lights that follow one another round the edges, and the black between.
    pub glow: [Rgb; 3],
    pub ground: Rgb,
    pub air: Air,
    pub letters: Type,
}

pub const EMBER: Look = Look {
    sung: [0xFA, 0x1E, 0x02],
    past: [0xBA, 0x7A, 0x06],
    next: [0xC6, 0x82, 0x10],
    mark: [0xFE, 0xB0, 0x54],
    on_mark: [0xFA, 0x1E, 0x02],
    depth: [0xFA, 0xB4, 0x04],
    glow: [[0xD0, 0x84, 0x4A], [0xC4, 0x3A, 0x1E], [0x9A, 0x68, 0x14]],
    ground: [0x14, 0x0C, 0x06],
    air: Air::Grain,
    letters: Type::Heavy,
};
pub const HAZE: Look = Look {
    sung: [0x94, 0x7A, 0xAE],
    past: [0xC2, 0xB0, 0xD0],
    next: [0xC2, 0xB0, 0xD0],
    mark: [0xC2, 0xB0, 0xD0],
    on_mark: [0x3E, 0x2C, 0x56],
    depth: [0x5C, 0x46, 0x78],
    glow: [[0x86, 0x6C, 0xA6], [0xA6, 0xA2, 0xB0], [0x74, 0x5E, 0x98]],
    ground: [0x19, 0x15, 0x1C],
    air: Air::Haze,
    letters: Type::Serif,
};
pub const CLEAR: Look = Look {
    sung: [0xCA, 0xB8, 0xD8],
    past: [0x9E, 0xB2, 0x9E],
    next: [0xA8, 0xCC, 0xB4],
    mark: [0x8F, 0x87, 0x50],
    on_mark: [0xF6, 0xF4, 0xE8],
    depth: [0x7C, 0x76, 0x48],
    glow: [[0xB0, 0xA4, 0x5E], [0xAA, 0xC6, 0xB2], [0xD2, 0xBE, 0xE0]],
    ground: [0x17, 0x16, 0x11],
    air: Air::Clear,
    letters: Type::Bold,
};
pub const NEON: Look = Look {
    sung: [0xE4, 0x02, 0xC4],
    past: [0xCE, 0xD2, 0x1E],
    next: [0x8A, 0x10, 0x78],
    mark: [0xCE, 0xD2, 0x1E],
    on_mark: [0x12, 0x02, 0x10],
    depth: [0xE0, 0x4C, 0x3C],
    glow: [[0xE6, 0x1E, 0xB4], [0xC8, 0xCC, 0x24], [0xDC, 0x40, 0x3C]],
    ground: [0, 0, 0],
    air: Air::Edge,
    letters: Type::Heavy,
};
/// Ink on paper, without any light.
pub const PAPER: Look = Look {
    sung: [0xF6, 0x36, 0x02],
    past: [0xBE, 0x8E, 0x22],
    next: [0xBE, 0x8E, 0x22],
    mark: [0xFE, 0xB2, 0x6A],
    on_mark: [0xF6, 0x36, 0x02],
    depth: [0xBE, 0x8E, 0x22],
    glow: [[0xFE, 0xB2, 0x6A]; 3],
    ground: [0xFF, 0xFB, 0xFA],
    air: Air::Plain,
    letters: Type::Wide,
};

/// The sets of colours Sir can choose, by name; a song without a cover takes one of them too.
pub const SETS: [(&str, Look); 5] = [("ember", EMBER), ("haze", HAZE), ("clear", CLEAR), ("neon", NEON), ("paper", PAPER)];

/// The set of that name.
pub fn set_named(name: &str) -> Option<Look> {
    SETS.iter().find(|(set, _)| set.eq_ignore_ascii_case(name.trim())).map(|(_, look)| *look)
}

impl Look {
    /// The label's colour as that of a word: ink on paper, where the label's would hardly read.
    pub fn third(&self) -> Rgb {
        if self.air == Air::Plain { [0x30, 0x1C, 0x12] } else { self.mark }
    }

    /// On the way to another look (`x` 0-1): its light and its type at once, the colours by degrees.
    pub fn mixed(&self, to: &Look, x: f32) -> Look {
        let mix = |a: Rgb, b: Rgb| std::array::from_fn(|c| (f32::from(a[c]) + (f32::from(b[c]) - f32::from(a[c])) * x).round() as u8);
        Look {
            sung: mix(self.sung, to.sung),
            past: mix(self.past, to.past),
            next: mix(self.next, to.next),
            mark: mix(self.mark, to.mark),
            on_mark: mix(self.on_mark, to.on_mark),
            depth: mix(self.depth, to.depth),
            glow: std::array::from_fn(|k| mix(self.glow[k], to.glow[k])),
            ground: mix(self.ground, to.ground),
            ..*to
        }
    }
}

/// What a line is in the world of blocks (`Kind::World`): a scene of Fairy's film (`mc_film`),
/// after the owner's video (2026-12-18). The chorus is the video's own shots, word by word; the
/// verses go on in its style (a verse after the chorus tells what came later: `later`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// He walks through a meadow at sunrise; something glints ahead.
    Wander,
    /// A lush cave's mouth: he first sees her in the shafts of light.
    Sight,
    /// Her wings unfold in stained glass.
    Design,
    /// Islands of blocks floating in pastel clouds.
    Dream,
    /// The two together; hearts and her warm light.
    Charm,
    /// Her magic: glyphs whirl and a ring of flowers blooms.
    Magic,
    /// Carried up a shaft of moss and blossom to its rim.
    Higher,
    /// Down the shaft, each word a block of its own stuff; he lands in petals.
    Fall,
    /// She flies in; her wings; the world goes grey; a heart in the void, a heart over a village.
    Fairy,
    /// The village; a book opens on a library's desk.
    Book,
    /// Words in ink on the pages; a heart torn through; a whirl of amethyst.
    Spell,
    /// A beam of light, a moon of pixels, a runway of squares with fire and gold.
    Daring,
    /// A garden drawn as a heart; a heart in chains; a golden hook; the reef.
    Took,
    /// She fishes his heart out of a pond; his own hand; she dissolves.
    Real,
    /// A pond at night: a ripple at each hum, and her stars.
    Hum,
    /// Years go by over one hill: suns and moons, the seasons.
    Years,
    /// Her flowers wilt; the words crumble.
    Vanish,
    /// He walks a long road alone at dusk.
    Road,
    /// A fire at night; her figure in the flames.
    Fire,
    /// Flint and steel; candles lit one by one.
    Lighter,
}

impl Place {
    /// The same line of a verse sung after the chorus: what came later.
    pub fn later(self) -> Place {
        match self {
            Place::Wander => Place::Years,
            Place::Sight => Place::Vanish,
            Place::Design => Place::Road,
            Place::Dream => Place::Fire,
            Place::Charm | Place::Magic => Place::Lighter,
            other => other,
        }
    }
}

/// What stands behind a whole song's words, whatever style they are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Backdrop {
    /// Flames rising from below, embers in the air.
    Inferno,
    /// Coloured panels painted over in black.
    Paint,
    /// A card table under a lamp: felt, chips and dice.
    Table,
    /// Stage lights through smoke over a crowd.
    Stage,
    /// A night of rolling cloud lit from within, forks of lightning on the hits, rain.
    Storm,
    /// Crates of dynamite at the edges, a hazard band, smoke and dust shaken loose on the hits.
    Blast,
    /// A dark bell tower: its arch and beam, the great bell swinging, rings of sound.
    Belfry,
    /// A boxing ring under one hard light, its ropes and posts, stripes in the dark.
    Ring,
    /// Curtains of northern lights over a dark sea, ice floes, a longship, snow.
    Aurora,
    /// A window at night: a large pale moon, stars, sand drifting through the air.
    Night,
    /// Broad bands of red, white and black that move a notch on the hits.
    Stripes,
    /// A theatre: velvet curtains, a gilded arch, footlights and a spotlight.
    Theatre,
    /// Fronds at the edges, a neon city glowing through the leaves, eyes in the dark.
    Jungle,
    /// A bright empty room in perspective whose floor slides slowly away.
    Room,
    /// A night road rushing at Sir and a rev counter that jumps into the red on the hits.
    Speed,
    /// A wireframe floor of early computer pictures running at Sir, a wall of screens.
    Grid,
    /// Diagonal wedges of red and black, a circle and crop marks, as on a poster of the twenties.
    Agitprop,
    /// Snow falling in layers, a frosted window's edges, a warm light far off.
    Snowfall,
    /// A dark lounge: a microphone on its stand, a soft cone of light, the lights of a bar behind.
    Lounge,
    /// A lit dance floor in perspective and a mirror ball scattering spots of light.
    Dancefloor,
    /// The inside of an iron suit's helmet: its visor's readouts, the arc reactor, the sky it flies.
    Helmet,
    /// An arena seen from backstage: velvet dark, a jukebox's chrome arch, spotlights from above.
    Jukebox,
    /// A city's roofs at dusk, webs in the corners, the shadows printed in dots.
    Rooftops,
    /// A cinema's screen between black bars, in film grain and drifting smoke.
    Cinema,
    /// A scene the kit draws from the song's recipe (`party_scenes`, by its show's title).
    Scene(&'static str),
}

/// Where a song's words stand on the screen (`Score::stage`), so the scene of a song is composed
/// round them: the whole screen; a column at one side with the scene beside it; the lower third,
/// as a subtitle; the upper part, as a headline; or the picture between a cinema screen's black
/// bars. A tall screen stacks what a wide one sets side by side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Stage {
    #[default]
    Whole,
    Left,
    Right,
    Low,
    High,
    Cinema,
}

/// How a phrase goes as the next one comes (`Score::exit`): one way or another by the phrase, as
/// the styles in turn have it; or only fading; sliding aside; dropping away; the eye coming closer
/// through it; or going back from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Exit {
    #[default]
    Any,
    Fade,
    Slide,
    Drop,
    Closer,
    Back,
}

/// Where in a song a moment stands, for what stands behind its words (`Score::part`): before its
/// first phrase (s until it), in a verse or a chorus, in a break between phrases (how long the
/// break is, and how far into it, s), or after the last phrase (s since).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Intro { left: f32 },
    Verse,
    Chorus,
    Break { long: f32, into: f32 },
    Outro { since: f32 },
}

// ------------------------------------------------------------------------------ the score ----

/// A word and from when to when it is sung (s into the song), the phrase it stands in, and its
/// place there.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub from: f32,
    pub to: f32,
    pub phrase: usize,
    pub place: usize,
    pub symbol: Option<&'static str>,
    /// Set off from the others (on a label, or filling the screen): a phrase has one at most.
    pub strong: bool,
    /// What it does while it is sung, by what it means.
    pub act: Option<Act>,
    /// How many times it was said right before (na, na, na).
    pub again: usize,
}

/// Words that belong together, until when they stand, and how they are shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    pub first: usize,
    pub n: usize,
    pub from: f32,
    pub until: f32,
    pub kind: Kind,
    /// Where styles take turns: what this one's words are set in, and whether the colours of the
    /// sung word and of those before it change places.
    pub letters: Option<Type>,
    pub swapped: bool,
    /// The sung line it stands in (`sung_lines`), and where in the world of blocks (None: as the
    /// line falls).
    pub line: usize,
    pub place: Option<Place>,
    /// Whether its line stands in the chorus (set by a song's own show, `party_shows::stage`).
    pub chorus: bool,
}

/// A song's words as they are shown, and, where the song has a show of its own (`party_shows`),
/// what stands behind them all, where the world of blocks is while nothing is sung, where on the
/// screen the words stand and how a phrase goes.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Score {
    pub words: Vec<Word>,
    pub phrases: Vec<Phrase>,
    pub backdrop: Option<Backdrop>,
    pub between: Option<Place>,
    pub stage: Stage,
    pub exit: Exit,
}

/// A word stands on the screen this much before it is sung (s): its entrance lands on it.
const EARLY: f32 = 0.05;
/// Nobody sings two words in less (s): where they are timed closer and the line has the time, the
/// second one waits.
const LEAST: f32 = 0.08;
/// The most words and letters a phrase holds.
const WORDS: usize = 7;
const LETTERS: usize = 36;
/// How long a phrase stands after its last word when nothing follows (s).
const STAYS: f32 = 2.2;

fn letters(words: &[&str]) -> usize {
    words.iter().map(|w| w.chars().count()).sum()
}

/// The words of a line and when each begins to be sung (0-1 of the line), by their letters.
pub fn words_of(line: &str) -> Vec<(&str, f32)> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let (total, mut before) = (letters(&words).max(1) as f32, 0.0);
    words
        .into_iter()
        .map(|w| {
            let at = before / total;
            before += w.chars().count() as f32;
            (w, at)
        })
        .collect()
}

/// A word as it is shown: without the signs that only a written line needs (what asks or calls
/// out keeps its own). Nothing is left of a sign that stood alone.
fn plain(word: &str) -> &str {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric() && !"!?'\u{2019}&+$€%#*".contains(c));
    if word.contains(|c: char| c.is_alphanumeric() || c == '&') { word } else { "" }
}

/// The words of a line and from when to when each is sung: as they were timed, else spread over
/// the line by their letters (it is sung over most of the time until the next, six seconds at
/// most).
fn sung(line: &Line, next: f32) -> Vec<(&str, f32, f32)> {
    let words = words_of(&line.text);
    if words.len() == line.words.len() {
        return words.into_iter().zip(&line.words).map(|((w, _), (from, to))| (w, *from, *to)).collect();
    }
    let length = ((next - line.at) * 0.85).clamp(0.5, 6.0);
    let at = |i: usize| line.at + length * words.get(i).map_or(1.0, |w| w.1);
    words.iter().enumerate().map(|(i, (w, _))| (*w, at(i), at(i + 1))).collect()
}

/// Where a line is cut into phrases (the first word of each): halved where a comma stands near
/// the middle, until each half is short.
fn cuts(words: &[&str], first: usize, into: &mut Vec<usize>) {
    let all = letters(words) as f32;
    if words.len() <= WORDS && all <= LETTERS as f32 || words.len() < 4 {
        into.push(first);
        return;
    }
    let worth = |k: usize| {
        let pause = words[k - 1].ends_with([',', ';', ':', '.', '!', '?', ')']) || words[k].starts_with('(');
        (letters(&words[..k]) as f32 / all - 0.5).abs() - if pause { 0.3 } else { 0.0 }
    };
    let k = (2..words.len() - 1).min_by(|a, b| worth(*a).total_cmp(&worth(*b))).unwrap_or(words.len() / 2);
    cuts(&words[..k], first, into);
    cuts(&words[k..], first + k, into);
}

/// Whether words that begin at `starts` are sung quickly: four in a row (or all three) with less
/// than this between them (s).
pub(crate) fn hurried(starts: &[f32]) -> bool {
    const QUICK: f32 = 0.22;
    let n = starts.len().min(4);
    n > 2 && starts.windows(n).any(|w| w[n - 1] - w[0] < QUICK * (n - 1) as f32)
}

/// The lines of the song that have words.
pub fn sung_lines(lyrics: &Lyrics) -> Vec<&Line> {
    lyrics.lines.iter().filter(|l| l.text.chars().any(char::is_alphanumeric)).collect()
}

/// The song's words as they are shown, in those styles in turn.
/// `seed` is the song's own number (`seed`), so it always looks the same.
pub fn score(lyrics: &Lyrics, turns: &[Kind], seed: u64) -> Score {
    let others = others_words(lyrics);
    let lines = sung_lines(lyrics);
    let by_word = lyrics.by_word();
    let (mut out, mut quick) = (Score::default(), vec![false; lines.len()]);
    for (i, line) in lines.iter().enumerate() {
        let next = lines.get(i + 1).map_or(line.at + 8.0, |l| l.at);
        // (A line whose words nobody timed yet is sung as the same one was before it: a chorus.)
        let before = lines[..i].iter().rev().find(|l| line.words.is_empty() && !l.words.is_empty() && l.text.eq_ignore_ascii_case(&line.text) && l.words[l.words.len() - 1].0 - l.at < next - line.at);
        let line = &before.map_or_else(|| (*line).clone(), |l| Line { words: l.words.iter().map(|w| (w.0 - l.at + line.at, w.1 - l.at + line.at)).collect(), ..(*line).clone() });
        // (Cut into phrases by the line as it is written, shown plain.)
        let timed: Vec<_> = sung(line, next).into_iter().filter(|w| !plain(w.0).is_empty()).collect();
        let pace = if by_word || line.words.is_empty() {
            timed.iter().map(|w| w.1).collect::<Vec<_>>()
        } else {
            let untimed = Line { at: line.at, text: line.text.clone(), words: Vec::new() };
            sung(&untimed, next).into_iter().filter(|w| !plain(w.0).is_empty()).map(|w| w.1).collect()
        };
        quick[i] = hurried(&pace);
        let words: Vec<&str> = timed.iter().map(|w| w.0).collect();
        let mut starts = Vec::new();
        cuts(&words, 0, &mut starts);
        for (k, start) in starts.iter().enumerate() {
            let end = starts.get(k + 1).copied().unwrap_or(words.len());
            let (first, phrase) = (out.words.len(), out.phrases.len());
            // (One word is set off now and then: the longest, where the phrase has others.)
            let strong = (seed.wrapping_add(phrase as u64 * 7) % 5 < 3 && end - start > 1).then(|| (*start..end).max_by_key(|j| letters(&words[*j..=*j]).min(9) * 8 + (*j + phrase) % 8)).flatten();
            for j in *start..end {
                let (text, from, to) = (plain(timed[j].0), timed[j].1, timed[j].2);
                // (A line that runs on into the next is over as that one begins.)
                let last = out.words.last().map_or(0.0, |w: &Word| w.from);
                let from = (from - EARLY).max(if j > 0 { last + LEAST } else { 0.0 }).min(next - EARLY - 0.04 * (words.len() - j) as f32).max(last + 0.01);
                let again = out.words.last().filter(|w| w.text.eq_ignore_ascii_case(text) && from - w.from < 2.0).map_or(0, |w| w.again + 1);
                let meant = !others.contains(&&*stem(text));
                // ("Green Goblin" is one name, though "green" alone does nothing.)
                let named = |k: usize| words.get(k + 1).and_then(|next| act(&format!("{}_{}", stem(words[k]), stem(next))));
                let what = named(j).or_else(|| named(j.checked_sub(1)?)).or_else(|| act(text).filter(|_| meant));
                out.words.push(Word { text: text.to_string(), from, to: to.min(next).max(from + 0.05), phrase, place: j - start, symbol: symbol(text).filter(|_| meant), strong: strong == Some(j), act: what, again });
            }
            out.phrases.push(Phrase { first, n: end - start, from: out.words[first].from, until: 0.0, kind: turns[0], letters: None, swapped: false, line: i, place: None, chorus: false });
        }
    }
    // Two to four sung lines per turn. Leave room for a pair at the end, and count neither
    // phrase cuts nor seconds: a seek or a new word timing must land on the same turn.
    let mut pack = Pack::new(turns, seed);
    let mut runs = Vec::new();
    let mut start = 0;
    while start < lines.len() {
        let left = lines.len() - start;
        let end = start + if left < 4 { left } else { 2 + pack.one_of((left - 3).min(3)) };
        runs.push((start..end, pack.next()));
        start = end;
    }
    // Deal an alternative for every turn, even if it is never used. It must differ from
    // both neighbours, so retiming one quick passage cannot move a later change of style.
    let calm: Vec<_> = turns.iter().copied().filter(|k| CALM.contains(k)).collect();
    let mut steady = (calm.iter().collect::<std::collections::HashSet<_>>().len() >= 3).then(|| Pack::new(&calm, seed));
    let mut phrases = out.phrases.iter_mut().peekable();
    for (i, (lines, card)) in runs.iter().enumerate() {
        let mut chosen = *card;
        if let Some(steady) = &mut steady {
            let neighbours = [i.checked_sub(1), Some(i + 1)].map(|j| runs.get(j?).map(|(_, c)| c.0));
            let mut other = steady.next();
            while neighbours.contains(&Some(other.0)) {
                other = steady.next();
            }
            if quick[lines.clone()].contains(&true) {
                chosen = other;
            }
        }
        while let Some(p) = phrases.next_if(|p| p.line < lines.end) {
            (p.kind, p.letters, p.swapped) = chosen;
        }
    }
    for i in 0..out.phrases.len() {
        let next = out.phrases.get(i + 1).map_or(f32::MAX, |p| p.from);
        let p = &mut out.phrases[i];
        p.until = next.min(out.words[p.first + p.n - 1].to + STAYS);
    }
    out
}

/// A style, letters of its own and whether its colours are swapped.
type Card = (Kind, Option<Type>, bool);

/// The styles that take turns as a pack of cards: shuffled, gone through, shuffled again, and
/// none so soon after it was there. Each turn has its own type and its own use of the colours,
/// so a style that comes back looks another.
struct Pack<'a> {
    cards: &'a [Kind],
    left: Vec<Kind>,
    last: Vec<Kind>,
    chance: u64,
}

impl<'a> Pack<'a> {
    fn new(cards: &'a [Kind], seed: u64) -> Self {
        Self { cards, left: Vec::new(), last: Vec::new(), chance: seed | 1 }
    }

    /// One of `n`, the same one for the same song.
    fn one_of(&mut self, n: usize) -> usize {
        self.chance ^= self.chance << 13;
        self.chance ^= self.chance >> 7;
        self.chance ^= self.chance << 17;
        (self.chance >> 24) as usize % n
    }

    fn next(&mut self) -> Card {
        if let [only] = self.cards {
            return (*only, None, false);
        }
        // (The last few are passed over; when no others are left, the pack is shuffled anew.)
        let others = |left: &[Kind], last: &[Kind]| -> Vec<usize> { (0..left.len()).filter(|i| !last.contains(&left[*i])).collect() };
        let mut open = others(&self.left, &self.last);
        if open.is_empty() {
            self.left = self.cards.to_vec();
            open = others(&self.left, &self.last);
        }
        let card = open[self.one_of(open.len())];
        let kind = self.left.swap_remove(card);
        self.last.push(kind);
        if self.last.len() > (self.cards.len() / 2).min(4) {
            self.last.remove(0);
        }
        const OTHER: [Type; 12] = [Type::Heavy, Type::Bold, Type::Serif, Type::Wide, Type::Narrow, Type::Narrow, Type::Retro, Type::Retro, Type::Marker, Type::Brush, Type::Sign, Type::Sign];
        let letters = (self.one_of(9) >= 4).then(|| OTHER[self.one_of(OTHER.len())]);
        (kind, letters, self.one_of(3) == 0)
    }
}

impl Score {
    /// The phrase that stands at `t`, and the last word begun: None between phrases.
    pub fn at(&self, t: f32) -> Option<(usize, usize)> {
        let word = self.words.partition_point(|w| w.from <= t).checked_sub(1)?;
        let phrase = self.words[word].phrase;
        (t < self.phrases[phrase].until).then_some((phrase, word))
    }

    /// When the next phrase begins after `t`.
    pub fn next(&self, t: f32) -> Option<f32> {
        self.phrases.iter().map(|p| p.from).find(|from| *from > t)
    }

    /// Where in the song `t` stands (`Part`). A song without words is all intro.
    pub fn part(&self, t: f32) -> Part {
        if let Some((phrase, _)) = self.at(t) {
            return if self.phrases[phrase].chorus { Part::Chorus } else { Part::Verse };
        }
        let before = self.phrases.iter().rev().find(|p| p.until <= t);
        match (before, self.next(t)) {
            (None, next) => Part::Intro { left: next.map_or(f32::MAX, |n| n - t) },
            (Some(p), Some(next)) => Part::Break { long: next - p.until, into: t - p.until },
            (Some(p), None) => Part::Outro { since: t - p.until },
        }
    }
}

/// A song's own number: the same song always gets the same one, on every PC and every start.
pub fn seed(title: &str, artist: &str) -> u64 {
    let mut h = format!("{}\u{1f}{}", title.trim().to_lowercase(), artist.trim().to_lowercase()).bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    // (Mixed, so a title one letter apart is another look altogether.)
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^ h >> 33
}

// ---------------------------------------------------------------------------- the symbols ----

/// The symbol that stands beside a word, and the words it stands beside.
const SYMBOLS: &str = "
\u{2B50} star stars stern sterne
\u{1F319} moon moonlight mond mondlicht
\u{2600} sun sunshine sunlight summer sonne sonnenschein sommer
\u{1F327} rain raining regen
\u{2744} snow winter cold frozen schnee kalt
\u{26A1} lightning thunder electric power energy blitz donner strom
\u{1F525} fire burn burning burns flame flames hot feuer brennen brennt flammen heiß
\u{1F30A} wave waves ocean sea water river meer welle wellen wasser fluss
\u{1F308} rainbow regenbogen
\u{2601} cloud clouds sky wolke wolken
\u{1F30D} world earth welt erde
\u{1F3D9} city town downtown stadt
\u{1F3E0} home house haus zuhause heim
\u{1F6AA} door doors tür türen
\u{1F6E3} road highway street streets straße straßen
\u{1F5FA} map karte
\u{1F697} car cars drive driving auto fahren
\u{2708} plane fly flying flight fliegen flieg flugzeug
\u{1F682} train zug
\u{26F5} boat ship sail boot schiff
\u{1F680} rocket space rakete
\u{1F483} dance dancing dancer tanz tanzen tanzt
\u{1F389} party celebrate feier feiern
\u{1F3B5} music song songs melody musik lied lieder melodie
\u{1F3A4} sing singing singer mic voice singen stimme
\u{1F3B8} guitar rock gitarre
\u{1F941} drum drums beat trommel
\u{1F4FB} radio
\u{2764} love loving lover heart hearts liebe herz herzen lieben
\u{1F494} heartbreak heartbroken herzschmerz
\u{1F48B} kiss kisses kissing lips kuss küsse küssen lippen
\u{1F440} eyes eye augen auge
\u{270B} hand hands hände
\u{1F463} feet step steps walk walking füße schritte
\u{1F9E0} mind brain head kopf
\u{1F480} dead death die skull tod tot sterben
\u{1F47B} ghost ghosts geist geister
\u{1F608} devil demon demons hell teufel hölle
\u{1F607} angel angels heaven engel himmel
\u{1F64F} pray prayer god lord bete gott
\u{1F451} king queen crown könig königin krone
\u{1F48E} diamond diamonds gold golden diamanten
\u{1F4B0} money cash rich geld reich
\u{1F3C6} win winner champion sieger
\u{1F3AE} game games spiel
\u{1F511} key keys schlüssel
\u{23F0} time clock hour hours zeit uhr stunde stunden
\u{1F4C5} day days monday friday saturday sunday tag tage
\u{1F303} night nights midnight tonight nacht nächte mitternacht
\u{1F305} morning sunrise dawn sunset morgen
\u{1F4A4} sleep sleeping dream dreams dreaming schlaf schlafen traum träume träumen
\u{1F6CF} bed bett
\u{1F377} wine drink drunk wein
\u{1F37A} beer bier
\u{2615} coffee kaffee
\u{1F36C} sweet candy sugar honey süß zucker
\u{1F339} rose roses flower flowers rosen blume blumen
\u{1F331} life live alive grow leben lebt
\u{1F333} tree trees forest baum bäume wald
\u{1F98B} butterfly butterflies schmetterling schmetterlinge
\u{1F426} bird birds vogel vögel
\u{1FABD} wing wings flügel
\u{1F43A} wolf wolves
\u{1F981} lion löwe
\u{1F40D} snake schlange
\u{1F40E} horse horses pferd pferde
\u{1F436} dog dogs hund
\u{1F431} cat katze
\u{1F54A} free freedom peace frei freiheit frieden
\u{1F4A7} tear tears cry crying träne tränen weinen
\u{1F60A} smile smiling happy lächeln glücklich glück
\u{1F4AC} talk talking word words wort worte reden
\u{2709} letter letters message brief
\u{1F4F1} phone call calling telefon
\u{1F4F7} picture pictures photo camera bild bilder foto
\u{1F4D6} book story page buch geschichte
\u{270F} write writing draw schreiben schreib
\u{1F4A1} light lights licht lichter
\u{2728} magic shine shining sparkle magie
\u{1FA9E} mirror spiegel
\u{1F457} dress kleid
\u{1F45F} shoes schuhe
\u{1F48D} ring
\u{1F381} gift present geschenk
\u{1F4A3} bomb dynamite bombe
\u{1F5E1} knife sword blade messer
\u{1F3DD} island beach insel strand
\u{26F0} mountain mountains hill berg berge
\u{1F4AA} strong stronger strength stark kraft
\u{1F44A} fight fighting fighter kampf kämpfen
\u{1F3C3} run running runaway laufen rennen lauf
\u{1F91D} friend friends freund freunde
\u{1F476} baby child kind
\u{1F32A} storm tornado sturm
\u{26D3} chain chains ketten
\u{1F514} bell bells glocke glocken
\u{1F3AC} movie film
\u{1FA78} blood blut
\u{1F9B4} bone bones knochen
\u{1F47D} alien
\u{1FA90} planet galaxy universe universum
\u{1F9CA} ice eis
\u{1F916} robot machine maschine";

/// The symbol for a word of the song, if it has one.
pub fn symbol(word: &str) -> Option<&'static str> {
    static BY_WORD: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
        SYMBOLS.lines().filter_map(|l| l.split_once(' ')).flat_map(|(symbol, words)| words.split(' ').map(move |w| (w, symbol))).collect()
    });
    BY_WORD.get(&*stem(word)).copied()
}

/// The words of the two tables that mean something else in this song's language: no skull stands
/// beside a German "die", and no child beside "kind of". The small words tell the language; in a
/// third one neither is meant.
fn others_words(lyrics: &Lyrics) -> Vec<&'static str> {
    const ENGLISH: &str = "die dies hell fast fall falls fell gift ran drum lies bell elf sin mist";
    const GERMAN: &str = "kind lied brief boot tag spring fort stark strand tot tote fee held hai grab";
    let count = |small: &[&str]| lyrics.lines.iter().flat_map(|l| l.text.split_whitespace()).filter(|w| small.iter().any(|s| s.eq_ignore_ascii_case(w))).count();
    let (english, german) = (count(&["the", "and", "you", "my", "it's", "don't"]), count(&["und", "ich", "nicht", "der", "das", "ist", "mich"]));
    let mut others = Vec::new();
    if german >= english {
        others.extend(ENGLISH.split(' '));
    }
    if english >= german {
        others.extend(GERMAN.split(' '));
    }
    others
}

/// A word as the two tables have it: "sun's", "SUN!" and "sun" are one, and so are "burnin'" and
/// "burning".
fn stem(word: &str) -> String {
    let word = word.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase().replace('\u{2019}', "'");
    let word = word.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '\'');
    match word.strip_suffix("in'") {
        Some(doing) if doing.chars().count() > 1 => format!("{doing}ing"),
        _ => word.split('\'').next().unwrap_or_default().to_string(),
    }
}

// ------------------------------------------------------------------------ what words do ----

/// What a word does while it is sung, by what it means (`gui_party_acts` draws it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd)]
pub enum Act {
    /// It burns, freezes, bleeds, weeps, stands in the rain, swims.
    Fire,
    Ice,
    Blood,
    Tears,
    Rain,
    Wave,
    /// Its letters drop in, or float up.
    Fall,
    Rise,
    /// It cracks and its pieces drift apart; it trembles under rings of sound; it bursts.
    Break,
    Shake,
    Burst,
    /// It beats like a heart, gleams like gold, stands in the dark under a lamp.
    Love,
    Shine,
    Dark,
    /// Its letters turn about; it tears along; they hop.
    Spin,
    Speed,
    Dance,
    /// It blows away as dust, throws lightning, loses its picture.
    Fade,
    Shock,
    Glitch,
    /// Coins rain, notes rise.
    Rich,
    Music,
    /// It swells, shrinks, sways double, nods off.
    Grow,
    Shrink,
    Drunk,
    Sleep,
    /// It names somebody (`gui_party_beings`): out of the dark and of fairy tales,
    Goblin,
    Fairy,
    Magic,
    Ghost,
    Devil,
    Angel,
    Vampire,
    Monster,
    Slime,
    Dragon,
    King,
    Joker,
    Alien,
    Skull,
    Santa,
    /// a grave, and death,
    Grave,
    Dead,
    /// out of the comics,
    Hero,
    Webbed,
    Armour,
    Hulk,
    /// with a blade, claws, eight legs, none, a fin; or of steel.
    Slash,
    Claw,
    Spider,
    Snake,
    Shark,
    Steel,
    /// The man of the bats, a colour, a fortune and the seven sins (`gui_party_vices`).
    Bat,
    Colour(u8, u8, u8),
    Mogul,
    Pride,
    Envy,
    Greed,
    Lust,
    Gluttony,
    Sloth,
    Wrath,
    /// The sky and what lives under it (`gui_party_nature`).
    Sun,
    Moon,
    Star,
    Space,
    World,
    Cloud,
    Wind,
    Rainbow,
    Butterfly,
    Bloom,
}

/// What the words do, in English and German. (`iron_man`: those two together.)
pub const ACTS: [(Act, &str); 85] = [
    (Act::Fire, "fire fires burn burning burns burned burnt flame flames hot heat hell feuer brennen brennt brenn brenne brennend flamme flammen heiß hitze hölle glut lava volcano vulkan phoenix phönix"),
    (Act::Ice, "cold ice icy frozen freeze freezing froze winter snow snowing chill kalt kalte kälte eis frost frieren friert schnee gefroren eiskalt"),
    (Act::Blood, "blood bleed bleeding bleeds bloody kill killer knife blut bluten blutet töten messer"),
    (Act::Tears, "tear tears cry crying cried cries weep weeping melt melting sad träne tränen weinen weint weine weinst schmelzen schmilzt traurig"),
    (Act::Rain, "rain raining rainy rains storm stormy regen regnet sturm gewitter"),
    (Act::Wave, "wave waves water ocean sea river swim swimming drown drowning drowned flow sail welle wellen wasser meer fluss schwimmen ertrinken ozean mermaid mermaids meerjungfrau poseidon fish fishes fisch fische"),
    (Act::Fall, "fall falling falls fell fallen down drop drops dropped dropping below fällt falle runter unten nieder"),
    (Act::Rise, "rise rising up fly flying flies flight high higher sky skies heaven wings float floating fliegen fliegt flieg fliege hoch höher himmel flügel oben steigen schweben"),
    (Act::Break, "break breaking breaks broke broken shatter shattered crash crashing crack cracked smash heartbreak heartbroken brechen bricht zerbrochen kaputt gebrochen zerbricht"),
    (Act::Shake, "shake shaking loud louder scream screaming shout bass boom bang earthquake noise roar rumble laut lauter schrei schreien schreit beben bebt krach wackelt"),
    (Act::Burst, "explode explodes explosion bomb dynamite blow party celebrate fireworks surprise explodieren bombe feier feiern knall knallt"),
    (Act::Love, "love loves loving lover loved heart hearts kiss kisses kissing kissed liebe lieben liebst liebt herz herzen kuss küsse küssen verliebt cupid amor"),
    (Act::Shine, "shine shining shines gold golden goldene goldener goldenes goldenen diamond diamonds glitter sparkle light lights bright brighter glow glowing licht lichter glanz glänzen scheinen scheint leuchten leuchtet"),
    (Act::Dark, "dark darkness darker night nights midnight shadow shadows blind dunkel dunkelheit nacht nächte schatten"),
    (Act::Spin, "spin spinning spins turn turning turned turns around round circle circles twist twisted roll rolling dizzy wheel drehen dreh dreht rund kreis rollen"),
    (Act::Speed, "run running runs ran fast faster drive driving race racing speed rush quick hurry ride riding rennen renn rennt laufen lauf schnell schneller fahren fahr rasen"),
    (Act::Dance, "dance dancing dances dancer move moving moves jump jumping bounce bouncing groove tanz tanzen tanzt tanze spring springen springt beweg bewegen"),
    (Act::Fade, "gone away goodbye bye lost lose losing disappear vanish smoke thanos dust memory memories forget forgotten forgot dream dreams dreaming weg fort verloren vergessen rauch staub traum träume träumen"),
    (Act::Shock, "electric electricity lightning thunder shock power energy voltage strom blitz blitze donner energie elektrisch thor zeus flash"),
    (Act::Glitch, "glitch crazy insane mad madness wrong lie lies liar lying error robot computer machine sick verrückt wahnsinn falsch lüge lügen irre krank maschine"),
    (Act::Rich, "money cash rich dollar dollars bag bags bank millions million billion geld reich millionen kohle"),
    (Act::Mogul, "billionaire billionaires millionaire millionaires trillionaire trillionaires tycoon mogul milliardär milliardäre milliardärin millionär millionäre millionärin luxury luxurious luxus wealth wealthy fortune reichtum vermögen mansion mansions yacht casino jackpot"),
    // (The seven sins. What is black glows pale; „weiß“ is left out, for it mostly means „knows“.)
    (Act::Pride, "pride proud prideful arrogant arrogance vanity peacock stolz stolze stolzer hochmut hochmütig eitel eitelkeit arroganz pfau"),
    (Act::Envy, "envy envious jealous jealousy neid neidisch eifersucht eifersüchtig"),
    (Act::Greed, "greed greedy gier gierig habgier habgierig geizig"),
    (Act::Lust, "lust lustful desire desires seduce seduction temptation sexy lips lipstick wollust begierde verführen verführung lippen lippenstift"),
    (Act::Gluttony, "gluttony glutton hungry hunger eat eats eating ate feast dinner food völlerei hungrig essen isst fressen frisst gefräßig"),
    (Act::Sloth, "sloth sloths lazy laziness faul faulheit faultier trägheit träge"),
    (Act::Wrath, "wrath anger angry rage raging furious fury hate hates hated hatred zorn zornig wut wütend hass hasse hasst hassen"),
    (Act::Colour(255, 34, 34), "red redder crimson scarlet ruby rubies rot rote roter rotes roten rotem rubin"),
    (Act::Colour(255, 128, 14), "orange oranges"),
    (Act::Colour(255, 226, 24), "yellow gelb gelbe gelber gelbes gelben gelbem"),
    (Act::Colour(34, 216, 84), "green greener emerald emeralds grün grüne grüner grünes grünen grünem smaragd"),
    (Act::Colour(20, 214, 206), "turquoise teal cyan aqua türkis"),
    (Act::Colour(44, 118, 255), "blue blues bluer sapphire navy blau blaue blauer blaues blauen blauem saphir"),
    (Act::Colour(156, 66, 255), "purple violet violets indigo ultraviolet lavender lila violett violette"),
    (Act::Colour(255, 92, 186), "pink magenta rosa rosarot rosarote pinke"),
    (Act::Colour(178, 106, 50), "brown chocolate bronze braun braune brauner braunes braunen schokolade"),
    (Act::Colour(150, 158, 176), "grey gray grau graue grauer graues grauen"),
    (Act::Colour(204, 218, 240), "silver silbern silber platinum chrome"),
    (Act::Colour(255, 255, 255), "white whiter ivory weiße weißer weißes weißen weißem"),
    (Act::Colour(0, 0, 0), "black blacker blackest ebony schwarz schwarze schwarzer schwarzes schwarzen schwarzem"),
    (Act::Music, "music song songs sing singing sings sang melody beat beats radio guitar musik lied lieder singen singt melodie gitarre"),
    (Act::Grow, "big bigger biggest huge giant grow growing grows everything forever strong stronger groß größer riesig wachsen alles ewig stark"),
    (Act::Shrink, "small smaller little tiny alone lonely quiet whisper nothing less klein kleiner leise allein einsam nichts weniger"),
    (Act::Drunk, "drunk drink drinking drinks wine beer whiskey vodka drugs tequila betrunken trinken trink wein bier wodka"),
    (Act::Sleep, "sleep sleeping tired asleep bed schlafen schlaf schläft müde bett"),
    (Act::Goblin, "green_goblin goblin goblins troll trolls ogre ogres gremlin gremlins orc orcs shrek grinch kobold kobolde kobolden grüner_kobold grüne_kobold grünen_kobold"),
    (Act::Fairy, "fairy fairies fairytale fairytales fairy_tale fairy_tales fairy_dust pixie pixies elf elves tinkerbell wonderland neverland enchanted fee feen elfe elfen feenstaub märchen märchenland wunderland"),
    (Act::Magic, "magic magical magician witch witches witchcraft wizard wizards sorcerer spell spells potion potions curse cursed abracadabra hocus_pocus genie merlin hexe hexen zauber zaubern zauberer zauberin magie magisch magische fluch verhext verzaubert"),
    (Act::Ghost, "ghost ghosts phantom phantoms haunted haunting haunts haunt spooky casper geist geister gespenst gespenster spuk spukt"),
    (Act::Devil, "devil devils demon demons satan lucifer evil villain villains wicked sin sins sinner sinners teufel dämon dämonen böse bösewicht sünde sünden"),
    (Act::Angel, "angel angels angelic halo holy saint saints engel heilig heilige heiligen heiligenschein schutzengel"),
    (Act::Vampire, "vampire vampires dracula bats fangs halloween vampir fledermaus fledermäuse"),
    (Act::Bat, "batman bat_man dark_knight gotham"),
    (Act::Monster, "monster monsters beast beasts creature creatures godzilla king_kong dinosaur dinosaurs frankenstein kraken biest ungeheuer dinosaurier"),
    (Act::Slime, "zombie zombies undead slime slimy toxic poison poisonous poisoned venom venomous acid radioactive giftig schleim säure vergiftet"),
    (Act::Dragon, "dragon dragons drache drachen"),
    (Act::King, "king kings queen queens crown crowns royal royals royalty throne prince princes princess princesses emperor majesty cinderella könig könige königin königinnen krone kronen thron prinz prinzen prinzessin kaiser"),
    (Act::Joker, "joker jokers clown clowns circus jester harlequin zirkus"),
    (Act::Alien, "alien aliens ufo ufos spaceship martian martians extraterrestrial abducted außerirdische außerirdischer außerirdischen raumschiff"),
    (Act::Skull, "skull skulls skeleton skeletons bone bones pirate pirates reaper skelett skelette knochen totenkopf pirat piraten sensenmann"),
    (Act::Grave, "grave graves gravestone gravestones tomb tombs tombstone tombstones coffin coffins cemetery cemeteries graveyard graveyards bury buried burying burial funeral funerals grab gräber grabstein grabsteine sarg särge friedhof friedhöfe begraben begräbnis beerdigt beerdigung gruft"),
    (Act::Dead, "dead death deaths deadly die dies died dying corpse corpses tot tote toten toter tod todes sterben stirbt starb gestorben leiche leichen"),
    (Act::Santa, "santa santa_claus christmas merry_christmas xmas reindeer rudolph snowman jingle weihnachten weihnacht weihnachtsmann nikolaus rentier schneemann christkind"),
    (Act::Hero, "hero heroes superhero superheroes superman super_man superwoman supergirl wonder_woman captain_america avengers captain held helden heldin superheld superhelden"),
    (Act::Webbed, "spiderman spider-man spider_man"),
    (Act::Armour, "ironman iron-man iron_man tony_stark jarvis"),
    (Act::Hulk, "hulk"),
    (Act::Slash, "sword swords blade blades katana ninja ninjas samurai slash slice sliced cut cuts cutting deadpool lightsaber jedi schwert schwerter klinge klingen schneiden schneidet"),
    (Act::Claw, "claw claws scratch scratched tiger tigers lion lions panther panthers black_panther wolf wolves werewolf wolverine catwoman kralle krallen kratzen löwe löwen wölfe werwolf"),
    (Act::Spider, "spider spiders web webs cobweb spinne spinnen spinnennetz"),
    (Act::Snake, "snake snakes serpent cobra viper python medusa anaconda schlange schlangen"),
    (Act::Shark, "shark sharks hai haie"),
    (Act::Steel, "iron steel metal titanium armor armour knight knights cyborg terminator eisen stahl metall titan rüstung ritter"),
    (Act::Sun, "sun suns sunshine sunlight sunny sunrise sunset summer summertime dawn sonne sonnen sonnenschein sonnenlicht sonnenaufgang sonnenuntergang sommer"),
    (Act::Moon, "moon moons moonlight moonshine mond mondlicht mondschein vollmond luna"),
    (Act::Star, "star stars starlight stardust starry shooting_star superstar superstars stern sterne sternen sternenhimmel sternschnuppe"),
    (Act::Space, "space galaxy galaxies universe planet planets cosmos cosmic orbit mars saturn jupiter venus astronaut rocket rockets milky_way universum weltall weltraum galaxie galaxien planeten rakete raketen milchstraße"),
    (Act::World, "world worlds earth globe welt welten erde weltweit"),
    (Act::Cloud, "cloud clouds cloudy fog mist wolke wolken nebel bewölkt"),
    (Act::Wind, "wind winds windy breeze tornado hurricane cyclone orkan wehen weht"),
    (Act::Rainbow, "rainbow rainbows unicorn unicorns color colors colour colours colorful colourful regenbogen einhorn einhörner bunt bunte bunter farbe farben"),
    (Act::Butterfly, "butterfly butterflies schmetterling schmetterlinge schmetterlingen"),
    (Act::Bloom, "flower flowers rose roses bloom blooming blossom blossoms garden sunflower blume blumen rosen blüte blüten blühen blüht garten"),
];

/// What a word of the song does while it is sung, if it does anything.
pub fn act(word: &str) -> Option<Act> {
    static BY_WORD: LazyLock<HashMap<&'static str, Act>> = LazyLock::new(|| ACTS.iter().flat_map(|(act, words)| words.split(' ').map(|w| (w, *act))).collect());
    BY_WORD.get(&*stem(word)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(lines: &[(f32, &str)]) -> Lyrics {
        Lyrics { lines: lines.iter().map(|(at, text)| Line { at: *at, text: text.to_string(), words: Vec::new() }).collect(), source: "a test".into(), placed: true }
    }

    /// Short phrases in order, each word in its time, whatever the lines are: a long one, one that
    /// runs into the next, backing words in brackets, a line of signs alone, a break.
    #[test]
    fn a_song_becomes_short_phrases_in_time() {
        let s = score(&song(&[(10.0, "One two three"), (14.0, "Every word in a colour of its own, and the bass shakes the whole room down"), (14.9, "Max (you know) Mustermann"), (16.0, "\u{266A}"), (40.0, "One more time"), (41.0, "Hey")]), &Kind::turns(""), 5);
        assert!(s.words.windows(2).all(|w| w[1].from > w[0].from && w[1].from - w[0].from < 30.0), "in order");
        assert!(s.words.iter().all(|w| w.to > w.from && !w.text.contains('\u{266A}')));
        for p in &s.phrases {
            let words: Vec<&str> = s.words[p.first..p.first + p.n].iter().map(|w| w.text.as_str()).collect();
            assert!(p.n <= WORDS && (letters(&words) <= LETTERS || p.n < 4), "short: {words:?}");
            assert!(p.until > s.words[p.first + p.n - 1].from && s.words[p.first..p.first + p.n].iter().enumerate().all(|(i, w)| w.place == i));
            assert!(s.words[p.first..p.first + p.n].iter().filter(|w| w.strong).count() <= 1);
        }
        assert!((s.words[0].from - (10.0 - EARLY)).abs() < 1e-3, "a breath early");
        // (The line that the next one cuts short is said before it.)
        let cut = s.words.iter().rposition(|w| w.text == "down").unwrap();
        assert!(s.words[cut].from < 14.9 && s.words[cut + 1].text == "Max");
        assert_eq!(s.at(5.0), None, "before the singing");
        assert_eq!(s.at(30.0), None, "in the break");
        assert_eq!(s.next(30.0), Some(40.0 - EARLY));
        assert_eq!(s.at(40.1).map(|(_, w)| s.words[w].text.as_str()), Some("One"));
        assert_eq!((s.at(99.0), s.next(99.0)), (None, None), "over");
        assert_eq!(score(&song(&[]), &Kind::turns(""), 1), Score::default());
    }

    /// Words that were timed one by one keep their times.
    #[test]
    fn timed_words_keep_their_times() {
        let mut lyrics = song(&[(10.0, "One two three"), (20.0, "Four")]);
        lyrics.lines[0].words = vec![(10.0, 10.4), (12.5, 13.0), (13.0, 15.0)];
        let s = score(&lyrics, &Kind::turns(""), 1);
        assert!(s.words.iter().zip([10.0, 12.5, 13.0, 20.0]).all(|(w, at)| (w.from - (at - EARLY)).abs() < 1e-3), "{:?}", s.words);
        lyrics.lines[0].words = vec![(10.0, 10.4), (12.5, 12.51), (12.51, 15.0)];
        let s = score(&lyrics, &Kind::turns(""), 1);
        assert!((s.words[2].from - s.words[1].from - LEAST).abs() < 1e-3, "timed on one another, they come one after the other");
    }

    /// As Whisper works the words' times in while a song plays, no phrase changes its style.
    #[test]
    fn words_timed_later_leave_the_styles_as_they_are() {
        let lines: Vec<(f32, String)> = (0..60).map(|i| (10.0 + i as f32 * 2.9, format!("Word number {i}, and then a good many others, until the line is over"))).collect();
        let mut lyrics = song(&lines.iter().map(|(at, text)| (*at, text.as_str())).chain([(184.0, "The end")]).collect::<Vec<_>>());
        let kinds = |lyrics: &Lyrics| score(lyrics, &Kind::turns(""), 9).phrases.iter().map(|p| p.kind).collect::<Vec<_>>();
        let before = kinds(&lyrics);
        for (i, line) in lyrics.lines.iter_mut().enumerate() {
            let n = line.text.split_whitespace().count();
            line.words = (0..n).map(|w| { let at = line.at + 0.3 + (w as f32 / n as f32).powf(0.5 + (i % 4) as f32 * 0.5) * 2.2; (at, at + 0.1) }).collect();
        }
        assert_eq!(kinds(&lyrics), before);

    }

    /// Even a four-line song gets a change. Never leave just one line for the last style.
    #[test]
    fn short_songs_change_style_without_a_lone_last_line() {
        let turns = Kind::turns("");
        for n in 1..=12 {
            let lyrics = song(&(0..n).map(|i| (i as f32 * 1.5, "Here we go")).collect::<Vec<_>>());
            for seed in 0..16 {
                let s = score(&lyrics, &turns, seed);
                let turns = s.phrases.chunk_by(|a, b| a.kind == b.kind).collect::<Vec<_>>();
                assert_eq!(turns.len() > 1, n >= 4);
                assert!(n == 1 || turns.iter().all(|g| (2..=4).contains(&g.len())));
            }
        }
    }

    /// The styles take turns every two to four whole lines: each comes once
    /// before any comes again, and none right after it was there. A pinned one stays as it is.
    #[test]
    fn the_styles_take_turns_unless_one_is_pinned() {
        let lines: Vec<(f32, &str)> = (0..400).map(|i| (10.0 + i as f32 * 1.1, "One two three")).collect();
        let score = |style: &str, seed: u64| score(&song(&lines), &Kind::turns(style), seed);
        let shown = |style: &str| { let mut shown: Vec<Kind> = score(style, 3).phrases.iter().map(|p| p.kind).collect(); shown.dedup(); shown };
        let every = shown(EVERY);
        for style in ["", EVERY, GLOWING] {
            let s = score(style, 3);
            let lengths: Vec<_> = s.phrases.chunk_by(|a, b| a.kind == b.kind).map(|g| g.len()).collect();
            assert!(lengths.iter().all(|n| (2..=4).contains(n)), "{style}: {lengths:?}");
            assert!((2..=4).all(|n| lengths.contains(&n)), "{style}: {lengths:?}");
        }
        assert!(Kind::all().all(|k| every[..NAMES.len()].contains(&k)), "every style comes up: {every:?}");
        let mixed = shown("");
        let glowing = mixed[..64].iter().filter(|k| GLOW.contains(k)).count();
        assert!((28..=36).contains(&glowing), "half of them are made for the glow: {glowing}");
        assert!(OTHERS.iter().all(|k| mixed.contains(k)) && shown(GLOWING).iter().all(|k| GLOW.contains(k)));
        for shown in [every, mixed] {
            assert!(shown.windows(5).all(|w| !w[1..].contains(&w[0])), "none so soon again: {shown:?}");
        }
        // (A style that comes back looks another.)
        let mix = score("", 3);
        assert!(mix.phrases.iter().filter_map(|p| p.letters.map(|l| format!("{l:?}"))).collect::<std::collections::HashSet<_>>().len() == 9 && mix.phrases.iter().any(|p| p.swapped));
        for kind in Kind::all() {
            assert!(score(kind.name(), 3).phrases.iter().all(|p| p.kind == kind && p.letters.is_none() && !p.swapped), "{kind:?}");
        }
        assert_eq!((Kind::named(""), Kind::named("fish eye"), Kind::named("purple")), (None, Some(Kind::Fisheye), None));
        assert_eq!((Kind::named("neon signs"), Kind::named("Sticker"), Kind::named("equalizer")), (Some(Kind::NeonSign), Some(Kind::Stickers), Some(Kind::Equaliser)));
        assert_eq!(score("", seed("A Song", "Max Mustermann")), score("", seed(" a song", "MAX MUSTERMANN")), "a song always looks the same");
    }

    /// No show and no mix stands its words in a box or rushes rings at Sir (2026-12-20).
    #[test]
    fn no_show_and_no_mix_stands_its_words_in_a_box() {
        let worn = crate::party_shows::SHOWS.iter().flat_map(|s| s.verse.iter().chain(s.chorus).chain(&s.last)).map(|s| s.0);
        for kind in worn.chain(Kind::turns("")).chain(Kind::turns(GLOWING)) {
            assert!(!BOXED.contains(&kind), "{kind:?}");
        }
    }

    /// Quick words come in a style that can be read at their pace, all through the turn it has.
    #[test]
    fn quick_words_get_a_style_they_can_be_read_in() {
        assert!(hurried(&[1.0, 1.2, 1.4, 1.6, 4.0]) && hurried(&[1.0, 1.15, 1.35]));
        assert!(!hurried(&[1.0, 1.3, 1.6, 1.9]) && !hurried(&[1.0, 1.1]) && !hurried(&[]));
        // (Every third line is rapped.)
        let mut lyrics = song(&(0..300).map(|i| (10.0 + i as f32 * 2.0, "One two three four five")).collect::<Vec<_>>());
        for (i, line) in lyrics.lines.iter_mut().enumerate() {
            let each = if i % 3 == 0 { 0.15 } else { 0.38 };
            line.words = (0..5).map(|w| (line.at + w as f32 * each, line.at + (w + 1) as f32 * each)).collect();
        }
        for style in ["", EVERY] {
            let s = score(&lyrics, &Kind::turns(style), 3);
            assert!(s.phrases.chunk_by(|a, b| a.kind == b.kind).all(|g| (2..=4).contains(&g.len())));
            assert!(s.phrases.iter().step_by(3).all(|p| CALM.contains(&p.kind)), "{style}: a quick line in a style for quick ones");
            assert!(s.phrases.iter().any(|p| !CALM.contains(&p.kind)), "{style}: the others have their turns");
            assert!(s.phrases.iter().step_by(3).map(|p| p.kind).collect::<std::collections::HashSet<_>>().len() > 5, "{style}: and not always the same one");
        }
        assert!(score(&lyrics, &Kind::turns(GLOWING), 3).phrases.iter().all(|p| GLOW.contains(&p.kind)), "what Sir keeps stays");
        // (A line that turns out quick while the song plays changes its own turn, and no later one.)
        let kinds = |lyrics: &Lyrics| score(lyrics, &Kind::turns(""), 3).phrases.iter().map(|p| p.kind).collect::<Vec<_>>();
        let before = kinds(&lyrics);
        let i = before.iter().position(|k| !CALM.contains(k)).unwrap();
        let at = lyrics.lines[i].at;
        lyrics.lines[i].words = (0..5).map(|w| (at + w as f32 * 0.15, at + (w + 1) as f32 * 0.15)).collect();
        let after = kinds(&lyrics);
        let end = i + before[i..].iter().take_while(|k| **k == before[i]).count();
        assert_eq!(&after[..i], &before[..i]);
        assert!(after[i..end].iter().all(|&k| k == after[i] && CALM.contains(&k)));
        assert_eq!(&after[end..], &before[end..]);
    }

    /// A word is shown without the signs that only a written line needs.
    #[test]
    fn words_are_shown_plain() {
        for (written, shown) in [("(\"Hello,\")", "Hello"), ("you?!", "you?!"), ("rock'n'roll;", "rock'n'roll"), ("burnin'", "burnin'"), ("\u{2014}", ""), ("...", ""), ("&", "&"), ("100%", "100%"), ("[Max]:", "Max")] {
            assert_eq!(plain(written), shown, "{written}");
        }
        let s = score(&song(&[(10.0, "\"Well \u{2014} hello,\" na na NA")]), &[Kind::Reel], 1);
        assert_eq!(s.words.iter().map(|w| (w.text.as_str(), w.again)).collect::<Vec<_>>(), [("Well", 0), ("hello", 0), ("na", 0), ("na", 1), ("NA", 2)]);
    }

    /// Every word that does something does one thing, and is found however the song writes it.
    #[test]
    fn words_do_what_they_say() {
        let mut seen = HashMap::new();
        for (what, words) in ACTS {
            for word in words.split(' ') {
                assert_eq!(seen.insert(word, what), None, "{word} is there twice");
                assert_eq!(act(word), Some(what), "{word}");
            }
        }
        assert_eq!((act("FIRE!"), act("burnin\u{2019}"), act("(heart's)"), act("the")), (Some(Act::Fire), Some(Act::Fire), Some(Act::Love), None));
    }

    /// Every word of each set reads on what it stands on.
    #[test]
    fn every_set_of_colours_reads() {
        let c = |c: Rgb| eframe::egui::Color32::from_rgb(c[0], c[1], c[2]);
        for (name, look) in SETS {
            // (On paper the red and the gold are heavy letters, which read at less.)
            let least = if look.air == Air::Plain { [2.6, 1.8] } else { [4.0, 2.0] };
            for (what, word, ground) in [("sung", look.sung, look.ground), ("past", look.past, look.ground), ("on its label", look.on_mark, look.mark)] {
                let held = crate::holo::contrast(c(word), c(ground));
                assert!(held >= least[usize::from(what == "on its label")], "{name}, {what}: {held:.1}");
            }
        }
    }

    /// A word that is two in English and German is the one its song means; in other languages neither.
    #[test]
    fn a_word_means_what_its_song_means() {
        let marked = |line: &str| score(&song(&[(10.0, line)]), &Kind::turns(""), 1).words.into_iter().filter(|w| w.symbol.is_some() || w.act.is_some()).map(|w| w.text).collect::<Vec<_>>();
        assert_eq!(marked("Die Nacht ist kalt und hell"), ["Nacht", "kalt"]);
        assert_eq!(marked("The kind of fire that will die"), ["fire", "die"]);
        assert!(marked("Die kind").is_empty());
    }

    /// Two words that are one name do together what it says, and alone what each says.
    #[test]
    fn a_name_of_two_words_is_one() {
        let acts = |line: &str| score(&song(&[(10.0, line)]), &Kind::turns(""), 1).words.into_iter().map(|w| w.act).collect::<Vec<_>>();
        assert_eq!(acts("The Green Goblin came"), [None, Some(Act::Goblin), Some(Act::Goblin), None]);
        assert!(matches!(acts("Green door")[..], [Some(Act::Colour(..)), None]), "a colour, and no goblin");
        assert_eq!(acts("Iron Man, iron door"), [Some(Act::Armour), Some(Act::Armour), Some(Act::Steel), None]);
        assert_eq!(acts("Der grüne Kobold und Spider-Man"), [None, Some(Act::Goblin), Some(Act::Goblin), None, Some(Act::Webbed)]);
    }

    #[test]
    fn a_word_has_its_symbol_in_both_languages() {
        for (word, same) in [("Star", "stern"), ("\"Rain,\"", "Regen"), ("sun's", "Sonne"), ("LOVE!", "liebe")] {
            assert!(symbol(word).is_some() && symbol(word) == symbol(same), "{word}");
        }
        assert_eq!((symbol("the"), symbol("")), (None, None));
        for line in SYMBOLS.lines().skip(1) {
            assert!(line.split(' ').count() > 1 && line.split(' ').next().is_some_and(|s| s.chars().count() == 1), "{line}");
        }
    }
}
