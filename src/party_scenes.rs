//! Songs whose show is drawn by the scene kit (`gui_party_kit`): the songs of Sir's Focus playlist
//! that have no module of their own (2026-12-19). Each is a recipe, data alone: its show (its
//! colours, the styles of its verses and of its chorus, where its words stand and how a phrase
//! goes), and the layers of its scene from the back to the front. A layer is one of the kit's
//! painters with its own numbers, two colours and how strongly it stands in each part of the song;
//! the song's emblem (`Paint::Motif`) is drawn from a few marks and brightens where it stands while
//! nothing is sung. Nothing in a scene moves with the beat (Sir, 2026-12-20: shaking, jumping and
//! beat-pumped shapes and growing rings distract from the words): it drifts, sways or turns slowly.
//!
//! Places are halves of the screen from its middle: x from -1 (the left edge) to 1 (the right), y
//! from -1 (the top) to 1 (the bottom). Sizes are halves of the screen's shorter side (its height
//! on a wide screen, its width on a tall one). Colours are 0xRRGGBB.

use crate::party_shows::{style, Shot, Show};
use crate::party_styles::{Air, Backdrop, Exit, Kind, Look, Rgb, Stage, Type};

#[path = "party_scenes_a.rs"]
mod a;
#[path = "party_scenes_b.rs"]
mod b;
#[path = "party_scenes_c.rs"]
mod c;
#[path = "party_scenes_d.rs"]
mod d;
#[path = "party_scenes_e.rs"]
mod e;
#[path = "party_scenes_f.rs"]
mod f;
#[path = "party_scenes_g.rs"]
mod g;
#[path = "party_scenes_h.rs"]
mod h;
#[path = "party_scenes_i.rs"]
mod i;

/// A song drawn by the kit.
pub struct Song {
    pub show: Show,
    /// What stands behind its words, from the back to the front.
    pub layers: &'static [Layer],
}

/// Every song of the kit.
pub fn songs() -> impl Iterator<Item = &'static Song> {
    a::SONGS.iter().chain(&b::SONGS).chain(&c::SONGS).chain(&d::SONGS).chain(&e::SONGS).chain(&f::SONGS).chain(&g::SONGS).chain(&h::SONGS).chain(&i::SONGS)
}

/// The song whose scene is `key` (its show's title).
pub fn find(key: &str) -> Option<&'static Song> {
    songs().chain(&crate::party_genres::SONGS).chain(crate::party_shows::records::RECORDS.iter().map(|r| &r.song)).find(|s| s.show.title == key)
}

/// A song of the kit: `title` and words of its `artist` as `party_shows::of` squashes them (lower
/// case letters and figures alone), its colours, its verses' lines in the styles of `verse` in turn,
/// its chorus in those of `chorus`, where its words stand and how a phrase goes, and its scene.
#[allow(clippy::too_many_arguments)]
pub const fn song(title: &'static str, artist: &'static str, look: Look, verse: &'static [Shot], chorus: &'static [Shot], stage: Stage, exit: Exit, layers: &'static [Layer]) -> Song {
    Song { show: Show { title, artist, look: Some(look), verse, chorus, last: None, backdrop: Some(Backdrop::Scene(title)), between: None, stage, exit }, layers }
}

/// 0xRRGGBB as a colour.
pub const fn hex(c: u32) -> Rgb {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// A song's colours: the word being sung, those before it, the one to come, a label behind a word
/// and the words on it, the depth of a word that has one, the three lights that go round the edges,
/// the black (keep it near black: the words must read on it), the light at the edges, the letters.
#[allow(clippy::too_many_arguments)]
pub const fn look(sung: u32, past: u32, next: u32, mark: u32, on_mark: u32, depth: u32, glow: [u32; 3], ground: u32, air: Air, letters: Type) -> Look {
    Look { sung: hex(sung), past: hex(past), next: hex(next), mark: hex(mark), on_mark: hex(on_mark), depth: hex(depth), glow: [hex(glow[0]), hex(glow[1]), hex(glow[2])], ground: hex(ground), air, letters }
}

/// One layer of a scene: what it draws, in which two colours (the main one and a second), and how
/// strongly it stands in each part of the song.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub paint: Paint,
    pub colours: [u32; 2],
    pub level: Level,
}

/// How strongly a layer stands in each part of a song (0 not at all, 1 fully, up to 1.5 for more of
/// it): before the first words, in a verse, in the seconds that climb to a chorus, in a chorus, in
/// a long break between words (a solo, a drop), after the last words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub intro: f32,
    pub verse: f32,
    pub build: f32,
    pub chorus: f32,
    pub solo: f32,
    pub outro: f32,
}

/// Always there, a little more in the chorus.
pub const STEADY: Level = Level { intro: 0.8, verse: 0.8, build: 0.9, chorus: 1.0, solo: 1.0, outro: 0.6 };
/// Quiet in the verses, full in the chorus and the solo.
pub const PEAKS: Level = Level { intro: 0.3, verse: 0.25, build: 0.6, chorus: 1.0, solo: 1.0, outro: 0.3 };

/// Where a layer stands at an edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Right,
}

/// What falls, rises or flies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Dot,
    /// A four-pointed glint.
    Spark,
    /// A glowing coal.
    Ember,
    Petal,
    Leaf,
    Drop,
    /// A shard of glass.
    Shard,
}

/// A frame round the whole screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rim {
    /// Bulbs of a marquee, a slow wave of light running along them.
    Bulbs,

    /// Brackets in the corners and ticks along the edges, as on an instrument.
    Ticks,
}

/// How a motif moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Stands, its light breathing slowly.
    Still,
    /// Swings slowly from its top like a pendulum.
    Sway,
    /// Turns round slowly, like a machine.
    Spin,
    /// Drifts up and down slowly, tilting.
    Float,
}

/// Which colour a mark of a motif takes: the layer's main or second colour, white light, or near
/// black (a hole, an eye).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Main,
    Second,
    Light,
    Dark,
}

/// A mark of a motif, in its own box from -1 to 1 each way (y down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// A filled ellipse about `at`, `r` its half width and half height, turned by `turn` (radians).
    Oval { at: (f32, f32), r: (f32, f32), turn: f32, ink: Ink },
    /// A filled shape through `pts` whose whole edge is seen from its middle (cut a bent one into
    /// several such parts).
    Shape { pts: &'static [(f32, f32)], ink: Ink },
    /// A line through `pts`, `width` thick.
    Line { pts: &'static [(f32, f32)], width: f32, ink: Ink },
    /// A circle's outline about `at`, `r` its radius, `width` thick.
    Ring { at: (f32, f32), r: f32, width: f32, ink: Ink },
    /// A pictograph of the party's symbol font (the outlines of the Noto Emoji), written as an
    /// escape (`"\u{1F682}"`, a steam engine), `size` high about `at`, turned by `turn`.
    Glyph { text: &'static str, at: (f32, f32), size: f32, turn: f32, ink: Ink },
}

/// What a layer draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    /// Light from the top in the main colour that falls to the second at `horizon` (y) and to black
    /// below it.
    Sky { horizon: f32 },
    /// `n` points of light that twinkle and drift sideways at `drift` (screens a second).
    Stars { n: u16, drift: f32 },
    /// `n` of `shape`, `size` large, falling at `speed` (halves of the screen a second; below 0 they
    /// rise), swaying `sway` (0-1) as they go.
    Fall { shape: Shape, n: u16, size: f32, speed: f32, sway: f32 },
    /// `n` drops of rain slanting by `slant` (-1..1), falling at `speed`.
    Rain { n: u16, slant: f32, speed: f32 },
    /// A floor of lines in perspective from `horizon` down, `cells` across, running at the eye at
    /// `speed` (rows a second).
    Grid { horizon: f32, speed: f32, cells: u8 },
    /// A disc (a sun, a moon, a planet) at `at`, `r` its radius, cut into `bands` towards its foot
    /// (0: whole), in a halo.
    Sun { at: (f32, f32), r: f32, bands: u8 },
    /// A city's skyline standing on `horizon`, up to `height` tall, its windows lit; `seed` gives
    /// another city.
    Skyline { horizon: f32, height: f32, seed: u8 },
    /// `rows` of hills, dunes, mountains or waves along `horizon`, up to `height` tall, `rough` from 0
    /// (rolling) to 1 (jagged), moving sideways at `speed` (the nearer row faster).
    Ridge { horizon: f32, height: f32, rough: f32, speed: f32, rows: u8 },
    /// `n` beams of light from `from`, fanned over `spread` (radians), sweeping at `sweep` (swings
    /// a second).
    Beams { n: u8, from: Edge, spread: f32, sweep: f32 },
    /// `n` thin lasers from `at`, fanned over `spread` (radians), sweeping at `sweep`.
    Lasers { n: u8, at: (f32, f32), spread: f32, sweep: f32 },
    /// `n` soft clouds of smoke or mist about `y`, `size` large, drifting at `speed`.
    Fog { n: u8, y: f32, size: f32, speed: f32 },
    /// `n` rays about `at`, turning `turn` (radians a second).
    Rays { at: (f32, f32), n: u8, turn: f32 },
    /// `n` ribbons of light waving across the screen about `y` (an aurora, plasma, a liquid),
    /// `waves` crests a screen, flowing at `speed`.
    Ribbons { n: u8, y: f32, waves: f32, speed: f32 },
    /// `n` broad bands across the screen at `angle` (radians: 0 upright), moving at `speed`.
    Stripes { n: u8, angle: f32, speed: f32 },
    /// The dots of a print over the screen, `size` apart, larger in the shadows below.
    Dots { size: f32 },
    /// The lines of a screen, `gap` apart, a soft bar rolling slowly down it.
    Scan { gap: f32 },
    /// A crowd's heads and raised hands along the bottom, `n` of them, `height` tall, in silhouette.
    Crowd { n: u8, height: f32 },
    /// A frame round the screen, `inset` from its edges.
    Frame { rim: Rim, inset: f32 },
    /// The song's emblem drawn from `art`: `n` of them in a row about `at`, each `size` high,
    /// moving as `moves`. While nothing is sung it brightens where it stands.
    Motif { art: &'static [Mark], at: (f32, f32), size: f32, n: u8, moves: Move },
    /// A cinema's black bars above and below the picture (2.39 times as wide as it is high; on a
    /// tall screen nearly square), a hairline in the main colour along their edges. The words of a
    /// song on `Stage::Cinema` stand inside it.
    Letterbox,
    /// The screen falling off to near black towards its edges from `reach` (0 the middle, 1 the
    /// corners) on, tinted by the main colour.
    Vignette { reach: f32 },

    /// `n` hairlines `gap` apart, the first at `at` (y down the screen where `across`, else x along
    /// it), the first in the second colour.
    Rules { n: u8, at: f32, gap: f32, across: bool },
    /// A soft pool of light about `at`, `r` its radius, the main colour at its heart falling through
    /// the second to nothing, breathing slowly.
    Light { at: (f32, f32), r: f32 },
    /// A road in perspective to a vanishing point on `horizon`: dark asphalt, an edge line in the
    /// main colour on each side and a centre line of dashes in the second, drifting towards the
    /// viewer at `speed` (rows a second; keep it under 0.2).
    Road { horizon: f32, speed: f32 },
    /// A chain-link fence across the lower part of the screen from `top` (y) down, its diamonds
    /// `cell` large, with posts and a top rail, still.
    Fence { top: f32, cell: f32 },
    /// The view from under water: `shafts` soft shafts of light falling from a rippling surface
    /// above, and a few slow bubbles.
    Surface { shafts: u8 },
    /// A 1970s record sleeve's wedge: `n` thick stripes bent in one curve, fanning from the corner
    /// `at` across the screen, the main colour fading into the second, drifting very slowly.
    Wedge { n: u8, at: (f32, f32) },
    /// A row of `n` tall gothic windows, `height` of the screen tall (1: its whole height), lit
    /// from behind in the main colour, their stone in the second.
    Arches { n: u8, height: f32 },
    /// A castle on a hill along `horizon`, towers up to `height` tall in the main colour's dusk,
    /// a few windows lit in the second; `seed` gives another castle.
    Castle { horizon: f32, height: f32, seed: u8 },
    /// Black marble across the screen with `veins` fine veins and hairlines in the main colour,
    /// a breath of the second colour in its depth.
    Marble { veins: u8 },
    /// A stage's light truss across the top with `lamps` hanging from it, each throwing a still
    /// beam down in the main colour and the second in turn.
    Truss { lamps: u8 },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::party_shows::{of, SHOWS};
    use crate::party_styles::{BOXED, GLOW};

    /// The songs of the Focus playlist (2026-12-19) that have no show of their own (three of the
    /// fifty got one on 2026-12-20), as the player names them (remasters, features, covers and
    /// all): each finds its scene.
    #[test]
    fn the_rest_of_the_focus_songs_each_find_their_scene() {
        let focus = [
            ("Crab Rave", "Noisestorm", "crabrave"),
            ("The Chain - 2004 Remaster", "Fleetwood Mac", "thechain"),
            ("Dirty Deeds Done Dirt Cheap", "AC/DC", "dirtydeedsdonedirtcheap"),
            ("It's a Long Way to the Top (If You Wanna Rock 'N' Roll)", "AC/DC", "itsalongwaytothetop"),
            ("Shoot to Thrill", "AC/DC", "shoottothrill"),
            ("Rock N Roll Train", "AC/DC", "rocknrolltrain"),
            ("Detroit Rock City", "KISS", "detroitrockcity"),
            ("Blitzkrieg Bop - 2016 Remaster", "Ramones", "blitzkriegbop"),
            ("Should I Stay or Should I Go - Remastered", "The Clash", "shouldistayorshouldigo"),
            ("The Kids Aren't Alright", "The Offspring", "thekidsarentalright"),
            ("Feel It Still", "Portugal. The Man", "feelitstill"),
            ("GOSSIP (feat. Tom Morello)", "Måneskin, Tom Morello", "gossip"),
            ("Feed the Machine", "Poor Man's Poison", "feedthemachine"),
            ("Lying from You", "Linkin Park", "lyingfromyou"),
            ("Figure.09", "Linkin Park", "figure09"),
            ("Toxicity", "System Of A Down", "toxicity"),
            ("For Whom The Bell Tolls - Remastered", "Metallica", "forwhomthebelltolls"),
            ("Can You Feel My Heart", "Bring Me The Horizon", "canyoufeelmyheart"),
            ("Oh No!", "MARINA", "ohno"),
            ("You Make My Dreams (Come True)", "Daryl Hall & John Oates", "youmakemydreams"),
            ("Don't Stop The Music", "Rihanna", "dontstopthemusic"),
            ("Locked out of Heaven", "Bruno Mars", "lockedoutofheaven"),
            ("Cake By The Ocean", "DNCE", "cakebytheocean"),
            ("Love You Like A Love Song", "Selena Gomez & The Scene", "loveyoulikealovesong"),
            ("Cupid - Twin Version", "FIFTY FIFTY", "cupid"),
            ("Attention", "Charlie Puth", "attention"),
            ("GODS", "League of Legends, NewJeans", "gods"),
            ("Luxury", "Azealia Banks", "luxury"),
            ("LET THE WORLD BURN", "Chris Grey", "lettheworldburn"),
            ("Shadow", "Livingston", "shadow"),
            ("Dracula (with JENNIE)", "Tame Impala, JENNIE", "dracula"),
            ("Arabella", "Arctic Monkeys", "arabella"),
            ("denial", "ptasinski, RJ Pasin", "denial"),
            ("1 AM", "Civ", "1am"),
            ("Discord", "The Living Tombstone, Eurobeat Brony", "discord"),
            ("Bombs Away", "Shotgun Willy", "bombsaway"),
            ("Married to the Bag", "Shotgun Willy", "marriedtothebag"),
            ("Warteliste", "Waifu Jackson", "warteliste"),
            ("Nutella Ficker", "Waifu Jackson", "nutellaficker"),
            ("Cool & Fresh", "Julien Bam, Julia Beautx", "coolfresh"),
            ("Tut uns leid", "Julien Bam", "tutunsleid"),
            ("Chabos wissen, wer der Babo ist - Swing / Jazz Version", "Marti Fischer", "chaboswissenwerderbaboist"),
            ("Houdini", "Eminem", "houdini"),
            ("Fun, Fun, Fun - From \"Despicable Me\"", "Pharrell Williams", "funfunfun"),
            ("Survivor / I Will Survive - Cover of Destiny's Child and Gloria Gaynor", "Glee Cast", "survivoriwillsurvive"),
            ("Carnival", "John Michael Howell", "carnival"),
            ("The Bidding", "Tally Hall", "thebidding"),
        ];
        assert_eq!(focus.len(), songs().count());
        for (title, artist, key) in focus {
            assert_eq!(of(title, artist).and_then(|s| s.backdrop), Some(Backdrop::Scene(key)), "{title} by {artist}");
            assert_eq!(find(key).map(|s| s.show.title), Some(key));
        }
        // (The band written plainly, a radio edit and a deluxe take keep it; another singer's song
        // of the same name has none.)
        assert_eq!(of("Gossip", "Maneskin").map(|s| s.title), Some("gossip"));
        assert_eq!(of("Shoot to Thrill - Radio Edit", "AC/DC").map(|s| s.title), Some("shoottothrill"));
        assert_eq!(of("Arabella [Deluxe]", "Arctic Monkeys").map(|s| s.title), Some("arabella"));
        assert!(of("Attention", "Max Mustermann").is_none());
    }

    /// Every scene's words stand out of its dark: the one sung, those sung and to come, and the
    /// third colour some styles give a word stay light enough to read on the scene behind them
    /// (dark ones sank into it, 2026-12-19).
    #[test]
    fn every_scenes_words_can_be_read() {
        let light = |c: [u8; 3]| -> f32 {
            let lin = |v: u8| { let v = f32::from(v) / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
            0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
        };
        for song in songs() {
            let look = song.show.look.expect("a scene has its colours");
            let (sung, past, next, third) = (light(look.sung), light(look.past), light(look.next), light(look.third()));
            assert!(sung > 0.24 && past > 0.3 && next > 0.2 && third > 0.15, "{}: sung {sung:.2}, past {past:.2}, next {next:.2}, third {third:.2}", song.show.title);
        }
    }

    /// Every scene has an emblem no other song wears, black under it, and the styles any song may
    /// wear: none of the glow styles, none another show has made its own, and none that stands its
    /// words in a box or rushes rings at Sir.
    #[test]
    fn every_scene_is_its_own() {
        let own: Vec<Kind> = SHOWS.iter().filter_map(|s| s.chorus.first()).map(|s| s.0).chain([Kind::World, Kind::Visor]).collect();
        let (mut emblems, mut sceneries, mut words) = (Vec::new(), Vec::new(), Vec::new());
        for song in songs() {
            let name = song.show.title;
            let glyphs: Vec<&str> = song.layers.iter().flat_map(|l| match l.paint {
                Paint::Motif { art, .. } => art.iter().filter_map(|m| match m { Mark::Glyph { text, .. } => Some(*text), _ => None }).collect(),
                _ => Vec::new(),
            }).collect();
            assert!(!glyphs.is_empty(), "{name} has no emblem");
            emblems.extend(glyphs.iter().map(|g| g.to_string()));
        }
        // (No scene is another's in other colours, the genres' included: none draws the same things
        // behind its words, and none sets them the same way: where, in what type and styles.)
        for song in songs().chain(&crate::party_genres::SONGS) {
            let (name, letters) = (song.show.title, song.show.look.map(|l| l.letters));
            let mut things: Vec<String> = song.layers.iter().filter(|l| !matches!(l.paint, Paint::Motif { .. })).map(|l| format!("{:?}", l.paint).split([' ', '(']).next().unwrap_or_default().to_string()).collect();
            things.sort();
            things.dedup();
            sceneries.push((things.join(" "), name));
            words.push((format!("{:?} {letters:?} {:?} {:?}", song.show.stage, song.show.verse.iter().map(|s| s.0).collect::<Vec<_>>(), song.show.chorus.iter().map(|s| s.0).collect::<Vec<_>>()), name));
            assert!(song.show.look.is_some_and(|l| l.ground.iter().all(|c| *c <= 0x20)), "{name}: its ground is not dark");
            for shot in song.show.verse.iter().chain(song.show.chorus) {
                assert!(!GLOW.contains(&shot.0) && !own.contains(&shot.0) && !BOXED.contains(&shot.0), "{name}: {:?}", shot.0);
            }
        }
        emblems.sort();
        assert!(emblems.windows(2).all(|w| w[0] != w[1]), "two scenes share an emblem");
        for list in [&mut sceneries, &mut words] {
            list.sort();
            assert!(list.windows(2).all(|w| w[0].0 != w[1].0), "{:?}", list.windows(2).find(|w| w[0].0 == w[1].0));
        }
    }
}
