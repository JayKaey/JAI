//! An artist, the title or the pace of the words identifies a genre. Each genre supplies a
//! palette, lighting and a range of presets. The playlist chooses once per recording.

use crate::lyric_source::Lyrics;
use crate::party_scenes::{scene, Song};
use crate::party_shows::{squash, Show};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// The kinds of music the party lyrics tell apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Genre {
    Rock,
    Metal,
    HipHop,
    Pop,
    Electronic,
    Indie,
    Cinematic,
}

use Genre::*;

/// The artists of each genre, as players write them.
const ARTISTS: [(Genre, &[&str]); 7] = [
    (Rock, &[
        "AC/DC", "Foreigner", "KISS", "Ramones", "The Clash", "The Offspring", "Fleetwood Mac", "Survivor", "Led Zeppelin", "The White Stripes", "Queen",
        "Guns N' Roses", "Motley Crue", "Dire Straits", "Franz Ferdinand", "Daryl Hall & John Oates", "Portugal. The Man", "Maneskin", "Poor Man's Poison",
        "The Rolling Stones", "The Beatles", "Aerosmith", "Bon Jovi", "Deep Purple", "Pink Floyd", "The Who", "Creedence Clearwater Revival", "Eagles", "Journey",
        "Boston", "Bruce Springsteen", "U2", "Green Day", "Blondie", "Van Halen", "Def Leppard", "Lynyrd Skynyrd", "ZZ Top", "Thin Lizzy", "Cheap Trick", "Bryan Adams",
        "The Kinks", "Rush", "Heart", "Toto", "Status Quo", "Scorpions", "Oasis", "Foo Fighters", "Nirvana", "Pearl Jam", "The Killers", "Kings of Leon", "Jet",
    ]),
    (Metal, &[
        "Metallica", "System Of A Down", "Linkin Park", "Bring Me The Horizon", "Iron Maiden", "Black Sabbath", "Slayer", "Megadeth", "Pantera", "Judas Priest",
        "Rammstein", "Slipknot", "Korn", "Disturbed", "Avenged Sevenfold", "Sabaton", "Motorhead", "Ozzy Osbourne", "Rob Zombie", "Marilyn Manson", "Evanescence",
        "Nightwish", "Lamb of God", "Gojira", "Mastodon", "Tool", "Deftones", "Trivium", "Papa Roach", "Breaking Benjamin", "Godsmack", "Five Finger Death Punch",
        "Architects", "Parkway Drive", "Powerwolf", "Dio", "Ghost", "Behemoth", "Dimmu Borgir", "Amon Amarth", "Skillet", "Three Days Grace", "Alice in Chains",
        "Rage Against The Machine", "Sleep Token", "Bad Omens", "Falling In Reverse", "Spiritbox", "Motionless In White",
    ]),
    (HipHop, &[
        "Eminem", "Azealia Banks", "Kendrick Lamar", "Drake", "Jay-Z", "Kanye West", "Snoop Dogg", "Dr. Dre", "2Pac", "The Notorious B.I.G.", "Nas", "50 Cent",
        "Ice Cube", "Wu-Tang Clan", "Run-D.M.C.", "Public Enemy", "OutKast", "Missy Elliott", "Nicki Minaj", "Cardi B", "Travis Scott", "Post Malone", "Lil Wayne",
        "Lil Nas X", "J. Cole", "Tyler, The Creator", "A$AP Rocky", "Future", "Migos", "Megan Thee Stallion", "Doja Cat", "Mac Miller", "Logic", "Macklemore",
        "Busta Rhymes", "LL Cool J", "Beastie Boys", "Cypress Hill", "Method Man", "Lauryn Hill", "Fugees", "Childish Gambino", "Juice WRLD", "Bad Bunny", "Capital Bra",
        "Bushido", "Sido", "Cro", "Kollegah", "Farid Bang", "RIN", "Apache 207", "Savas", "Eminem, Rihanna",
    ]),
    (Pop, &[
        "Rihanna", "Bruno Mars", "DNCE", "Selena Gomez", "FIFTY FIFTY", "Charlie Puth", "NewJeans", "MARINA", "Sia", "Taylor Swift", "Ariana Grande", "Dua Lipa",
        "Katy Perry", "Lady Gaga", "Britney Spears", "Madonna", "Beyonce", "Justin Bieber", "Ed Sheeran", "Harry Styles", "Billie Eilish", "Olivia Rodrigo",
        "The Weeknd", "Shawn Mendes", "Miley Cyrus", "Kelly Clarkson", "P!nk", "Adele", "Lizzo", "Sabrina Carpenter", "Camila Cabello", "Jonas Brothers", "One Direction",
        "Backstreet Boys", "NSYNC", "Spice Girls", "ABBA", "Michael Jackson", "Prince", "Cyndi Lauper", "Carly Rae Jepsen", "Meghan Trainor", "Lorde", "Ava Max",
        "Tate McRae", "BLACKPINK", "BTS", "TWICE", "IVE", "aespa", "Jamiroquai", "Pharrell Williams", "Glee Cast", "Nena", "Helene Fischer", "Lena", "Mark Forster",
    ]),
    (Electronic, &[
        "Noisestorm", "The Living Tombstone", "Daft Punk", "Deadmau5", "Skrillex", "Avicii", "Calvin Harris", "David Guetta", "Martin Garrix", "Marshmello", "Zedd",
        "Tiesto", "Swedish House Mafia", "Kavinsky", "Carpenter Brut", "The Midnight", "Gunship", "Perturbator", "Justice", "Moderat", "Kraftwerk", "Depeche Mode",
        "The Prodigy", "Chemical Brothers", "Fatboy Slim", "Aphex Twin", "Porter Robinson", "Madeon", "Flume", "Disclosure", "Kygo", "Alan Walker", "Illenium",
        "Gryffin", "Odesza", "Rezz", "Pendulum", "Knife Party", "Camelphat", "Eurobeat Brony", "Crab Rave", "Tiesto & Dzeko", "Cascada", "Scooter", "Alle Farben",
        "Robin Schulz", "Felix Jaehn", "Sash!", "Darude", "Zomboy", "Excision", "Virtual Riot", "Netsky", "Sub Focus", "Camo & Krooked", "Wolfgang Gartner",
    ]),
    (Indie, &[
        "Tame Impala", "Arctic Monkeys", "Civ", "Tally Hall", "Livingston", "Chris Grey", "Bon Iver", "Fleet Foxes", "Mumford & Sons", "The Lumineers", "Vampire Weekend",
        "Radiohead", "The Strokes", "Mac DeMarco", "Beach House", "Phoebe Bridgers", "Death Cab for Cutie", "Modest Mouse", "The National", "Sufjan Stevens",
        "Iron & Wine", "Nick Drake", "Elliott Smith", "Cigarettes After Sex", "Clairo", "Rex Orange County", "Men I Trust", "Wallows", "Glass Animals", "Foster the People",
        "MGMT", "Two Door Cinema Club", "The 1975", "Alt-J", "Cage the Elephant", "Of Monsters and Men", "Passenger", "Jack Johnson", "Norah Jones", "Lana Del Rey",
        "Hozier", "Ben Howard", "Angus & Julia Stone", "The Paper Kites", "Gregory Alan Isakov", "Joni Mitchell", "Bob Dylan", "Simon & Garfunkel", "Leonard Cohen",
        "Johnny Cash", "John Michael Howell", "Frank Sinatra", "Chet Baker", "Tom Odell", "Lord Huron", "Boy Pablo", "Beabadoobee", "Current Joys",
    ]),
    (Cinematic, &[
        "Hans Zimmer", "John Williams", "Howard Shore", "Ennio Morricone", "Ramin Djawadi", "Michael Giacchino", "Alan Silvestri", "James Horner", "Danny Elfman",
        "Thomas Bergersen", "Two Steps From Hell", "Audiomachine", "Brian Tyler", "Harry Gregson-Williams", "Jerry Goldsmith", "Bear McCreary", "Trent Reznor & Atticus Ross",
        "Vangelis", "Clint Mansell", "Max Richter", "Ludovico Einaudi", "Jozef Van Wissem", "Yann Tiersen", "Joe Hisaishi", "Nobuo Uematsu", "Yoko Shimomura", "Jeremy Soule",
        "Austin Wintory", "Lorne Balfe", "Junkie XL", "Steve Jablonsky", "Henry Mancini", "Bernard Herrmann", "Nino Rota", "Philip Glass", "Ludwig Goransson", "Mick Gordon",
        "Harry Potter Orchestra", "London Symphony Orchestra", "Royal Philharmonic Orchestra", "City of Prague Philharmonic Orchestra", "Hollywood Studio Symphony",
    ]),
];

/// In Genre order. Keep at least two fast-reading options per genre.
pub(crate) static SONGS: [Song; 7] = [
    scene!("genre-rock", "", [Slant, Ship, Rush, Stomp, Hinge, Broadside, Recoil], Shafts, -21.0, 0.62, 0.09, [0xFFE0A6, 0xD5D5DA, 0xFFA46C, 0xFF8217, 0x436DA1]),
    scene!("genre-metal", "", [Hinge, Torque, Echo, Slant, Warp, SilverType], Split, 53.0, -0.46, 0.10, [0xFFF0EA, 0xD1C2C5, 0xFF9276, 0xD4102A, 0x5C6E87]),
    scene!("genre-hiphop", "", [Flex, FollowFocus, Script, Hinge, Typeset, Mosaic, Clippings], Veil, 62.0, 0.75, 0.11, [0xFFF8DE, 0xCCC3D7, 0xF5CD73, 0xE9973A, 0x774FEA]),
    scene!("genre-pop", "", [Visual, Elastic, Prism, Glide, Reel, Scatter, Portal, Storyboard], Silk, 35.0, 0.68, 0.10, [0xFFF1FA, 0xBCD7FF, 0xFEA8D9, 0xFF3292, 0x297AEC]),
    scene!("genre-electronic", "", [Fisheye, FisheyeVisual, Warp, Torque, Constellation, Flex, Reel], Tide, -43.0, -0.44, 0.13, [0xB4FAFF, 0xC0C9ED, 0xF5AFF4, 0x01BFCB, 0x7637E6]),
    scene!("genre-indie", "", [Glide, Reel, Highlighter, Ship, FollowFocus, Typeset], Mist, 28.0, 0.54, 0.05, [0xFFF2D3, 0xBDE2CF, 0xF7BA88, 0xCE804C, 0x257561]),
    scene!("genre-cinematic", "", [Iris, SilverType, Cutscene, Echo, Glide, Constellation], Dusk, -6.0, -0.62, 0.04, [0xE2EAFF, 0xCCD8E9, 0xF5D99A, 0x448FDB, 0x98412F]),
];

/// A name as the table is read: letters and figures alone, without a leading "the".
fn key(name: &str) -> String {
    let k = squash(name);
    k.strip_prefix("the").filter(|r| r.len() > 2).map_or(k.clone(), str::to_string)
}

/// The artists of a credit ("A, B", "A & B", "A feat. B"), the whole credit first.
fn names(artist: &str) -> Vec<String> {
    let lower = artist.to_lowercase();
    let mut out = vec![artist.to_string()];
    let mut parts = vec![lower.clone()];
    for sep in [",", " & ", " feat.", " feat ", " ft.", " ft ", " featuring ", " with ", " and ", " x ", ";", " + "] {
        parts = parts.iter().flat_map(|p| p.split(sep).map(str::to_string).collect::<Vec<_>>()).collect();
    }
    out.extend(parts.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()));
    out
}

fn of_table(artist: &str) -> Option<Genre> {
    names(artist).iter().find_map(|n| {
        let k = key(n);
        ARTISTS.iter().find(|(_, list)| list.iter().any(|a| key(a) == k)).map(|(g, _)| *g)
    })
}

/// What the title says: a film's theme, a remix, an acoustic take.
fn of_title(title: &str) -> Option<Genre> {
    let t = title.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["main title", "soundtrack", " ost", "motion picture", "original score", "suite", "main theme", "orchestral"]) || t.ends_with(" theme") || t.contains(" theme ") {
        Some(Cinematic)
    } else if has(&["remix", "extended mix", " vip", "club mix", "radio mix", "bootleg"]) {
        Some(Electronic)
    } else if has(&["acoustic", "unplugged", "lo-fi", "lofi", "stripped"]) {
        Some(Indie)
    } else {
        None
    }
}

/// Sung quickly and for long: many words a second over at least six lines of five words or more
/// is rap (only lyrics whose words are timed can say).
fn of_pace(lyrics: &Lyrics) -> Option<Genre> {
    if !lyrics.by_word() {
        return None;
    }
    let (mut timed, mut fast) = (0, 0);
    for l in lyrics.lines.iter().filter(|l| l.words.len() >= 5) {
        let (from, to) = (l.words[0].0, l.words[l.words.len() - 1].1);
        timed += 1;
        if to > from && l.words.len() as f32 / (to - from) > 3.2 {
            fast += 1;
        }
    }
    (fast >= 6 && fast * 2 >= timed).then_some(HipHop)
}

fn cache() -> &'static Mutex<HashMap<String, Genre>> {
    static C: OnceLock<Mutex<HashMap<String, Genre>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// The genre of the song `title` by `artist`, whose words are `lyrics` (when known). An artist's
/// genre is kept once it is sure, so it does not change in the middle of a song.
pub fn genre(title: &str, artist: &str, lyrics: Option<&Lyrics>) -> Option<Genre> {
    let who = squash(artist);
    let kept = |g: Genre| {
        if !who.is_empty() {
            cache().lock().unwrap_or_else(|e| e.into_inner()).insert(who.clone(), g);
        }
        Some(g)
    };
    if let Some(g) = of_table(artist) {
        return kept(g);
    }
    if let Some(g) = cache().lock().unwrap_or_else(|e| e.into_inner()).get(&who).filter(|_| !who.is_empty()) {
        return Some(*g);
    }
    if let Some(g) = of_title(title) {
        return Some(g);
    }
    lyrics.and_then(of_pace).and_then(kept)
}

/// The party window asks once per track and again when previously missing lyrics arrive.
pub fn show(title: &str, artist: &str, lyrics: Option<&Lyrics>) -> Option<&'static Show> {
    SONGS.get(genre(title, artist, lyrics)? as usize).map(|s| &s.show)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyric_source::Line;
    use crate::party_scenes::find;

    const ALL: [Genre; 7] = [Rock, Metal, HipHop, Pop, Electronic, Indie, Cinematic];

    fn lyrics(words_per_line: usize, step: f32, lines: usize) -> Lyrics {
        let lines = (0..lines).map(|i| {
            let at = i as f32 * 8.0;
            Line { syllables: Vec::new(), at, text: "word ".repeat(words_per_line), words: (0..words_per_line).map(|w| (at + w as f32 * step, at + w as f32 * step + step * 0.9)).collect() }
        }).collect();
        Lyrics { lines, source: "own".into(), placed: true }
    }

    #[test]
    fn the_table_finds_artists_as_players_write_them() {
        assert_eq!(genre("x", "AC/DC", None), Some(Rock));
        assert_eq!(genre("x", "Måneskin, Tom Morello", None), Some(Rock));
        assert_eq!(genre("x", "METALLICA", None), Some(Metal));
        assert_eq!(genre("x", "Selena Gomez & The Scene", None), Some(Pop));
        assert_eq!(genre("x", "Charlie Puth feat. Max Mustermann", None), Some(Pop));
        assert_eq!(genre("x", "Daryl Hall & John Oates", None), Some(Rock));
        assert_eq!(genre("x", "The Clash", None), Some(Rock));
        assert_eq!(genre("x", "Eminem", None), Some(HipHop));
        assert_eq!(genre("x", "Tame Impala, JENNIE", None), Some(Indie));
        assert_eq!(genre("x", "Noisestorm", None), Some(Electronic));
        assert_eq!(genre("x", "Hans Zimmer", None), Some(Cinematic));
    }

    #[test]
    fn the_title_and_the_pace_tell_when_the_artist_is_unknown() {
        assert_eq!(genre("Main Title (From the Motion Picture)", "Max Mustermann", None), Some(Cinematic));
        assert_eq!(genre("Song - Extended Mix", "Max Mustermann", None), Some(Electronic));
        assert_eq!(genre("Song (Acoustic)", "Max Mustermann", None), Some(Indie));
        assert_eq!(genre("Song", "Erika Pace", Some(&lyrics(8, 0.2, 10))), Some(HipHop));
        // (Once sure, the artist's other songs keep it.)
        assert_eq!(genre("Other", "Erika Pace", None), Some(HipHop));
        assert_eq!(genre("Song", "Max Slow", Some(&lyrics(8, 0.6, 10))), None);
    }

    #[test]
    fn an_unknown_song_has_no_genre() {
        assert_eq!(genre("Song", "Max Mustermann", None), None);
        assert_eq!(genre("", "", None), None);
        assert!(show("Song", "Max Mustermann", None).is_none());
    }

    #[test]
    fn every_genre_has_its_scene_and_its_own_look() {
        let mut seen = Vec::new();
        for g in ALL {
            let name = format!("genre-{}", format!("{g:?}").to_lowercase());
            let scene = find(&name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(SONGS[g as usize].show.title, name, "the scenes stand in the genres' order");
            let key = format!("{:?} {:?} {:?}", scene.show.stage, scene.show.look.map(|l| l.letters), scene.show.verse.iter().chain(scene.show.chorus).map(|s| s.0).collect::<Vec<_>>());
            assert!(!seen.contains(&key), "{name} repeats another genre: {key}");
            seen.push(key);
            for shot in scene.show.verse.iter().chain(scene.show.chorus) {
                assert!(shot.0.is_verse(), "{name}: {:?}", shot.0);
            }
            assert!(scene.show.look.is_some_and(|l| l.ground.iter().all(|c| *c <= 0x20)), "{name}: its ground is not dark");
        }
        let (a, b) = (genre("x", "AC/DC", None), genre("x", "Eminem", None));
        assert_eq!((a, b), (Some(Rock), Some(HipHop)));
        assert_eq!(show("x", "Eminem", None).map(|s| s.title), Some("genre-hiphop"));
    }

    #[test]
    fn every_genres_words_can_be_read() {
        let light = |c: [u8; 3]| -> f32 {
            let lin = |v: u8| { let v = f32::from(v) / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
            0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
        };
        for song in SONGS.iter() {
            let look = song.show.look.expect("a scene has its colours");
            let (sung, past, next, third) = (light(look.sung), light(look.past), light(look.next), light(look.third()));
            assert!(sung > 0.24 && past > 0.3 && next > 0.2 && third > 0.15, "{}: sung {sung:.2}, past {past:.2}, next {next:.2}, third {third:.2}", song.show.title);
        }
    }
}
