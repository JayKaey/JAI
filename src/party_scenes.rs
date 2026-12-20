//! One lighting composition and a preferred lyric preset for each recording. The second choice
//! is used only when the previous track already wore the first. Neither owns any lyric text.

use crate::party_shows::Show;
use crate::party_styles::{Air, Look, Rgb, Type};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Light {
    Dusk,
    Silk,
    Shafts,
    Mist,
    Flare,
    Tide,
    Veil,
    Split,
}

/// Coordinates are relative to the frame. Direction is in degrees, drift in radians per second.
pub struct Song {
    pub show: Show,
    pub light: Light,
    pub direction: f32,
    pub offset: f32,
    pub drift: f32,
}

const fn hex(c: u32) -> Rgb {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// Bright ink, quieter ink, emphasis and the two colours of the light, all in sRGB.
pub(crate) const fn palette([ink, past, mark, a, b]: [u32; 5]) -> Look {
    let dim = hex(b);
    let dark = [3 + dim[0] / 30, 3 + dim[1] / 30, 5 + dim[2] / 30];
    Look {
        sung: hex(ink), past: hex(past), next: hex(past), mark: hex(mark), on_mark: dark,
        depth: hex(a), glow: [hex(a), hex(b), hex(mark)], ground: dark, air: Air::Haze, letters: Type::Wide,
    }
}

macro_rules! scene {
    ($title:literal, $artist:literal, [$($kind:ident),+], $light:ident, $angle:expr, $offset:expr, $speed:expr, $colors:expr) => {{
        use crate::party_scenes::{palette, Light, Song};
        use crate::party_shows::{style, Show};
        use crate::party_styles::{Backdrop, Exit, Kind, Stage};
        Song {
            show: Show {
                title: $title, artist: $artist, look: Some(palette($colors)),
                verse: &[$(style(Kind::$kind)),+], chorus: &[], last: None,
                backdrop: Some(Backdrop::Scene($title)), between: None, stage: Stage::Whole, exit: Exit::Fade,
            },
            light: Light::$light, direction: $angle, offset: $offset, drift: $speed,
        }
    }};
}
pub(crate) use scene;

static SONGS: [Song; 47] = [
    scene!("crabrave", "noisestorm", [FisheyeVisual, Warp], Tide, -12.0, 0.62, 0.143, [0x9FFFE2, 0xA6D8ED, 0xFFBB76, 0x05E5CC, 0x1858DC]),
    scene!("thechain", "fleetwoodmac", [Glide, Reel], Dusk, 5.0, 0.47, 0.047, [0xFFF0BD, 0xE2BDA1, 0xFFBF79, 0xF57C32, 0x385877]),
    scene!("dirtydeedsdonedirtcheap", "acdc", [Recoil, Broadside], Split, 26.0, -0.54, 0.084, [0xFFE7CB, 0xD4CBD1, 0xFFA36C, 0xFD4720, 0x834326]),
    scene!("itsalongwaytothetop", "acdc", [Ship, Hinge], Shafts, -34.0, 0.33, 0.073, [0xFFDC84, 0xDBCCBB, 0xFFF3B5, 0xE99529, 0xAD282D]),
    scene!("shoottothrill", "acdc", [Rush, Recoil], Flare, 41.0, 0.71, 0.116, [0xFFF0CE, 0xFFB698, 0xFFAB54, 0xFF5C0B, 0x9F0B20]),
    scene!("rocknrolltrain", "acdc", [Torque, Rush], Shafts, 85.0, -0.58, 0.126, [0xEDF9FF, 0xB6C5E0, 0xFF9B80, 0x6097EB, 0xC31A1E]),
    scene!("detroitrockcity", "kiss", [Broadside, Slant], Dusk, -16.0, 0.72, 0.095, [0xFFEF83, 0xEEC599, 0xFFA56C, 0xF99213, 0xC62364]),
    scene!("blitzkriegbop", "ramones", [Slant, Stomp], Split, -24.0, 0.36, 0.135, [0xFEF9F2, 0xCBCAD2, 0xFFAA75, 0xFB2732, 0x536178]),
    scene!("shouldistayorshouldigo", "theclash", [Hinge, Scatter], Split, 8.0, -0.43, 0.100, [0xF4FFD5, 0xC3D0C0, 0xFFB298, 0x5B8C56, 0xE34054]),
    scene!("thekidsarentalright", "offspring", [Stomp, Rush], Silk, 58.0, 0.68, 0.137, [0xFFF296, 0xDADBB7, 0xFFB267, 0xF96022, 0x1C7896]),
    scene!("feelitstill", "portugaltheman", [Elastic, Portal], Veil, -51.0, 0.54, 0.106, [0xFFF4BB, 0xD7D1C0, 0xFEAA81, 0xD53F58, 0x329690]),
    scene!("gossip", "maneskin", [Scatter, Clippings], Flare, -19.0, -0.76, 0.117, [0xFFD8E2, 0xE7B5D0, 0xFFB06A, 0xF41F57, 0x992852]),
    scene!("feedthemachine", "poormanspoison", [Highlighter, Clippings], Mist, 11.0, -0.51, 0.062, [0xFFF4E4, 0xD7BFAC, 0xF5C78B, 0xC88543, 0x596060]),
    scene!("lyingfromyou", "linkinpark", [Echo, Hinge], Veil, 72.0, 0.73, 0.092, [0xEBFCFF, 0xB8CBDE, 0xA6F4FA, 0x4996D4, 0x5050BE]),
    scene!("figure09", "linkinpark", [Script, Typeset], Split, 76.0, 0.53, 0.090, [0xBCFFED, 0xBFD5CA, 0xFFF197, 0x069C88, 0x678098]),
    scene!("toxicity", "systemofadown", [Warp, Slant], Dusk, 17.0, -0.66, 0.096, [0xFFE6A5, 0xE4CBB5, 0xF8A55C, 0xCC5016, 0xB8A064]),
    scene!("forwhomthebelltolls", "metallica", [SilverType, Hinge], Mist, -31.0, 0.68, 0.049, [0xFFEBCC, 0xADBCCC, 0xEDBB72, 0xBE7731, 0x69788E]),
    scene!("canyoufeelmyheart", "bringmethehorizon", [Iris, Fisheye], Silk, -69.0, -0.42, 0.074, [0xFFE8DA, 0xCCBDD7, 0xFFA989, 0xD33158, 0x6034CD]),
    scene!("ohno", "marina", [Storyboard, Elastic], Split, -55.0, -0.61, 0.119, [0xFFF4FE, 0xFAC1EA, 0xFEA7CE, 0xFF539E, 0x2148B2]),
    scene!("youmakemydreams", "darylhall", [Visual, Glide], Shafts, 31.0, 0.49, 0.093, [0xFFE199, 0xE8D5C9, 0x8EF4E7, 0xE99A41, 0x19879F]),
    scene!("dontstopthemusic", "rihanna", [Reel, Torque], Veil, 18.0, -0.72, 0.134, [0xFFF2FA, 0xFDC6EA, 0xFFADD1, 0xFA3194, 0x3823E1]),
    scene!("lockedoutofheaven", "brunomars", [Portal, FisheyeVisual], Flare, 8.0, 0.56, 0.102, [0xFFF1B2, 0xD7CCFA, 0xFFBA89, 0xFF8F27, 0x98477F]),
    scene!("cakebytheocean", "dnce", [Flex, Elastic], Tide, 14.0, 0.49, 0.113, [0xFFDE91, 0xF3BAD0, 0x72F5EE, 0x05CBD8, 0xFE4571]),
    scene!("loveyoulikealovesong", "selenagomez", [Prism, Visual], Silk, 24.0, 0.46, 0.080, [0xFFE0FC, 0xD2BEFE, 0xF1A2FF, 0xAD40D8, 0x5236B6]),
    scene!("cupid", "fiftyfifty", [Constellation, Prism], Mist, 34.0, 0.58, 0.064, [0xFFE5F0, 0xF8C0D4, 0xFFB9BD, 0xEB6790, 0x7A81EB]),
    scene!("attention", "charlieputh", [FollowFocus, Reel], Veil, -9.0, -0.48, 0.073, [0xFFF5DD, 0xBDCDE3, 0xFDAC91, 0xCC4627, 0x16568B]),
    scene!("gods", "newjeans", [Mosaic, Broadside], Shafts, 7.0, -0.74, 0.067, [0xFEF4BB, 0xCDDAFE, 0xFBD378, 0xFFC854, 0x29389D]),
    scene!("luxury", "azealiabanks", [Typeset, Flex], Silk, -18.0, 0.70, 0.095, [0xFFF9E6, 0xDBCABA, 0xF6CE85, 0xD7B978, 0x533782]),
    scene!("lettheworldburn", "chrisgrey", [Cutscene, Echo], Flare, 56.0, -0.65, 0.050, [0xFFE5CD, 0xEDBDAF, 0xF9AA6B, 0xFF4910, 0xA51338]),
    scene!("shadow", "livingston", [Fisheye, Iris], Mist, -49.0, -0.66, 0.043, [0xDFE8FF, 0xA8BFDD, 0x72D7EA, 0x3B6BCC, 0x363864]),
    scene!("dracula", "tameimpala", [SilverType, FollowFocus], Veil, 47.0, 0.45, 0.058, [0xFFE5EA, 0xF6B6CB, 0xFF98A1, 0xBC144D, 0x6439A8]),
    scene!("arabella", "arcticmonkeys", [Clippings, SilverType], Shafts, -58.0, 0.78, 0.061, [0xF4F4ED, 0xCACBD8, 0xBCBDDA, 0x7A738B, 0x667488]),
    scene!("denial", "ptasinski", [Reel, Echo], Tide, 65.0, -0.55, 0.108, [0xC9FFFA, 0xC0C4ED, 0xD1B0FF, 0x315DE1, 0x7C41D8]),
    scene!("1am", "civ", [Script, FollowFocus], Dusk, 0.0, 0.74, 0.052, [0xC8DCF9, 0xB3C4EB, 0xD59BFB, 0x4255C6, 0xBC4691]),
    scene!("discord", "thelivingtombstone", [Torque, Warp], Split, -68.0, 0.41, 0.141, [0xF0DEFF, 0xCCCAF5, 0x8DF3FF, 0x8634E6, 0x1ACEF4]),
    scene!("bombsaway", "shotgunwilly", [Stomp, Slant], Flare, -39.0, 0.68, 0.154, [0xFFE9B3, 0xCBCED9, 0xFFAB73, 0xF78221, 0x425485]),
    scene!("marriedtothebag", "shotgunwilly", [Flex, Hinge], Silk, 81.0, -0.58, 0.115, [0xD1FFCC, 0xC7DFCA, 0xF9D483, 0x1AAC71, 0xD3AD41]),
    scene!("warteliste", "waifujackson", [FollowFocus, Script], Veil, -76.0, 0.74, 0.077, [0xFFF3EB, 0xF2C4E5, 0xFCC09F, 0xDF5DA6, 0x494BB6]),
    scene!("nutellaficker", "waifujackson", [Hinge, Flex], Dusk, 37.0, 0.53, 0.100, [0xFFDEB6, 0xE6CAB3, 0xFEB96E, 0xC15E23, 0x843738]),
    scene!("coolfresh", "julienbam", [Ship, FisheyeVisual], Tide, -26.0, -0.58, 0.097, [0xCFFFF5, 0x9FDCF3, 0x99F1C4, 0x16DDBD, 0x0771EA]),
    scene!("tutunsleid", "julienbam", [Highlighter, Glide], Mist, -5.0, 0.39, 0.041, [0xFFF5D9, 0xDCCDC6, 0xF5B59F, 0xC7876F, 0x625A7B]),
    scene!("chaboswissenwerderbaboist", "martifischer", [Glide, Slant], Shafts, 24.0, -0.53, 0.072, [0xFFEDD3, 0xD8BD9B, 0xFABB61, 0xDB8A24, 0x6B254A]),
    scene!("houdini", "eminem", [Flex, FollowFocus], Split, 43.0, -0.69, 0.129, [0xFFF0C0, 0xD4D3E5, 0xF8A56E, 0xD6381B, 0x3856DA]),
    scene!("funfunfun", "pharrellwilliams", [Elastic, Visual], Tide, 32.0, 0.42, 0.116, [0xFFF39B, 0xE9DAB9, 0x87EDFF, 0xF6AC18, 0x2488EB]),
    scene!("survivoriwillsurvive", "gleecast", [Broadside, Hinge], Silk, -37.0, 0.59, 0.093, [0xFFFFEB, 0xF3C5E5, 0xFBCD83, 0xDD9827, 0xB225AD]),
    scene!("carnival", "johnmichaelhowell", [Iris, Prism], Flare, 68.0, 0.59, 0.069, [0xFDEBFA, 0xC3C6F1, 0xFFC48A, 0xE35265, 0x3236D1]),
    scene!("thebidding", "tallyhall", [Typeset, Clippings], Dusk, -42.0, -0.58, 0.080, [0xFFF6D6, 0xC7D7D5, 0xF5C662, 0xCF4232, 0x227596]),
];

pub fn songs() -> impl Iterator<Item = &'static Song> {
    SONGS.iter()
}

pub fn find(key: &str) -> Option<&'static Song> {
    songs().chain(&crate::party_genres::SONGS).find(|s| s.show.title == key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::party_shows::{of, SHOWS};
    use crate::party_styles::{Backdrop, Kind};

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

    #[test]
    fn every_scene_is_its_own() {
        let mut compositions = Vec::new();
        let mut primary = std::collections::HashSet::new();
        for song in songs() {
            let show = &song.show;
            let key = (song.light, song.direction, song.offset);
            assert!(!compositions.contains(&key), "duplicate lighting on {}", show.title);
            compositions.push(key);
            assert!(show.verse.len() == 2 && show.verse[0] != show.verse[1]);
            assert!(show.verse.iter().all(|s| s.0.is_verse()));
            assert!(SHOWS.iter().all(|s| s.title != show.title));
            primary.insert(show.verse[0].0);
        }
        assert_eq!(compositions.len(), 47);
        assert_eq!(primary, Kind::verse().collect());
    }
}
