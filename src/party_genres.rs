//! A song without a dedicated arrangement takes its stage from local tags,
//! recording and album cues, artist credits, playlist hints or vocal cadence.

use crate::lyric_source::Lyrics;
use crate::party_scenes::{look, song, Layer, Level, Paint, Song, Edge, STEADY, PEAKS};
use crate::party_shows::{squash, style, Show};
use crate::party_styles::{Air, Exit, Kind, Stage, Type};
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
    Punk,
    Unknown,
}

use Genre::*;

/// The artists of each genre, as players write them.
const ARTISTS: [(Genre, &[&str]); 8] = [
    (Punk, &["Ramones", "The Clash", "The Offspring", "Green Day", "Nirvana", "Pearl Jam", "The White Stripes", "Soundgarden", "Sex Pistols", "Sum 41", "The Hives", "Blink-182", "The Stooges", "Hole", "Black Flag", "Bad Religion", "Die Ärzte", "Die Toten Hosen", "Pixies", "Bush"]),
    (Rock, &[
        "AC/DC", "Foreigner", "KISS", "The Animals", "Yes", "Steppenwolf", "The Police", "Fleetwood Mac", "Survivor", "Led Zeppelin", "Queen",
        "Guns N' Roses", "Motley Crue", "Dire Straits", "Franz Ferdinand", "Daryl Hall & John Oates", "Portugal. The Man", "Maneskin", "Poor Man's Poison",
        "The Rolling Stones", "The Beatles", "Aerosmith", "Bon Jovi", "Deep Purple", "Pink Floyd", "The Who", "Creedence Clearwater Revival", "Eagles", "Journey",
        "Boston", "Bruce Springsteen", "U2", "Blondie", "Van Halen", "Def Leppard", "Lynyrd Skynyrd", "ZZ Top", "Thin Lizzy", "Cheap Trick", "Bryan Adams",
        "The Kinks", "Rush", "Heart", "Toto", "Status Quo", "Scorpions", "Oasis", "Foo Fighters", "The Killers", "Kings of Leon", "Jet",
    ]),
    (Metal, &[
        "DragonForce", "Blind Guardian", "Limp Bizkit", "Nine Inch Nails", "Metallica", "System Of A Down", "Linkin Park", "Bring Me The Horizon", "Iron Maiden", "Black Sabbath", "Slayer", "Megadeth", "Pantera", "Judas Priest",
        "Rammstein", "Slipknot", "Korn", "Disturbed", "Avenged Sevenfold", "Sabaton", "Motorhead", "Ozzy Osbourne", "Rob Zombie", "Marilyn Manson", "Evanescence",
        "Nightwish", "Lamb of God", "Gojira", "Mastodon", "Tool", "Deftones", "Trivium", "Papa Roach", "Breaking Benjamin", "Godsmack", "Five Finger Death Punch",
        "Architects", "Parkway Drive", "Powerwolf", "Dio", "Ghost", "Behemoth", "Dimmu Borgir", "Amon Amarth", "Skillet", "Three Days Grace", "Alice in Chains",
        "Rage Against The Machine", "Sleep Token", "Bad Omens", "Falling In Reverse", "Spiritbox", "Motionless In White",
    ]),
    (HipHop, &[
        "Hanumankind", "MF DOOM", "A Tribe Called Quest", "Eminem", "Azealia Banks", "Kendrick Lamar", "Drake", "Jay-Z", "Kanye West", "Snoop Dogg", "Dr. Dre", "2Pac", "The Notorious B.I.G.", "Nas", "50 Cent",
        "Ice Cube", "Wu-Tang Clan", "Run-D.M.C.", "Public Enemy", "OutKast", "Missy Elliott", "Nicki Minaj", "Cardi B", "Travis Scott", "Post Malone", "Lil Wayne",
        "Lil Nas X", "J. Cole", "Tyler, The Creator", "A$AP Rocky", "Future", "Migos", "Megan Thee Stallion", "Doja Cat", "Mac Miller", "Logic", "Macklemore",
        "Busta Rhymes", "LL Cool J", "Beastie Boys", "Cypress Hill", "Method Man", "Lauryn Hill", "Fugees", "Childish Gambino", "Juice WRLD", "Bad Bunny", "Capital Bra",
        "Bushido", "Sido", "Cro", "Kollegah", "Farid Bang", "RIN", "Apache 207", "Savas", "Eminem, Rihanna",
    ]),
    (Pop, &[
        "SZA", "Frank Ocean", "Usher", "Alicia Keys", "TLC", "H.E.R.", "Chappell Roan", "Rihanna", "Bruno Mars", "DNCE", "Selena Gomez", "FIFTY FIFTY", "Charlie Puth", "NewJeans", "MARINA", "Sia", "Taylor Swift", "Ariana Grande", "Dua Lipa",
        "Katy Perry", "Lady Gaga", "Britney Spears", "Madonna", "Beyonce", "Justin Bieber", "Ed Sheeran", "Harry Styles", "Billie Eilish", "Olivia Rodrigo",
        "The Weeknd", "Shawn Mendes", "Miley Cyrus", "Kelly Clarkson", "P!nk", "Adele", "Lizzo", "Sabrina Carpenter", "Camila Cabello", "Jonas Brothers", "One Direction",
        "Backstreet Boys", "NSYNC", "Spice Girls", "ABBA", "Michael Jackson", "Prince", "Cyndi Lauper", "Carly Rae Jepsen", "Meghan Trainor", "Lorde", "Ava Max",
        "Tate McRae", "BLACKPINK", "BTS", "TWICE", "IVE", "aespa", "Jamiroquai", "Pharrell Williams", "Glee Cast", "Nena", "Helene Fischer", "Lena", "Mark Forster",
    ]),
    (Electronic, &[
        "Kordhell", "INTERWORLD", "DVRST", "HOME", "The Glitch Mob", "Noisestorm", "The Living Tombstone", "Daft Punk", "Deadmau5", "Skrillex", "Avicii", "Calvin Harris", "David Guetta", "Martin Garrix", "Marshmello", "Zedd",
        "Tiesto", "Swedish House Mafia", "Kavinsky", "Carpenter Brut", "The Midnight", "Gunship", "Perturbator", "Justice", "Moderat", "Kraftwerk", "Depeche Mode",
        "The Prodigy", "Chemical Brothers", "Fatboy Slim", "Aphex Twin", "Porter Robinson", "Madeon", "Flume", "Disclosure", "Kygo", "Alan Walker", "Illenium",
        "Gryffin", "Odesza", "Rezz", "Pendulum", "Knife Party", "Camelphat", "Eurobeat Brony", "Crab Rave", "Tiesto & Dzeko", "Cascada", "Scooter", "Alle Farben",
        "Robin Schulz", "Felix Jaehn", "Sash!", "Darude", "Zomboy", "Excision", "Virtual Riot", "Netsky", "Sub Focus", "Camo & Krooked", "Wolfgang Gartner",
    ]),
    (Indie, &[
        "Nujabes", "Jinsang", "Joji", "Adrianne Lenker", "Big Thief", "Tame Impala", "Arctic Monkeys", "Civ", "Tally Hall", "Livingston", "Chris Grey", "Bon Iver", "Fleet Foxes", "Mumford & Sons", "The Lumineers", "Vampire Weekend",
        "Radiohead", "The Strokes", "Mac DeMarco", "Beach House", "Phoebe Bridgers", "Death Cab for Cutie", "Modest Mouse", "The National", "Sufjan Stevens",
        "Iron & Wine", "Nick Drake", "Elliott Smith", "Cigarettes After Sex", "Clairo", "Rex Orange County", "Men I Trust", "Wallows", "Glass Animals", "Foster the People",
        "MGMT", "Two Door Cinema Club", "The 1975", "Alt-J", "Cage the Elephant", "Of Monsters and Men", "Passenger", "Jack Johnson", "Norah Jones", "Lana Del Rey",
        "Hozier", "Ben Howard", "Angus & Julia Stone", "The Paper Kites", "Gregory Alan Isakov", "Joni Mitchell", "Bob Dylan", "Simon & Garfunkel", "Leonard Cohen",
        "Johnny Cash", "John Michael Howell", "Frank Sinatra", "Chet Baker", "Tom Odell", "Lord Huron", "Boy Pablo", "Beabadoobee", "Current Joys",
    ]),
    (Cinematic, &[
        "Hiroyuki Sawano", "Yuki Kajiura", "Kensuke Ushio", "Shiro Sagisu", "Yoko Kanno", "Kevin Penkin", "Hans Zimmer", "John Williams", "Howard Shore", "Ennio Morricone", "Ramin Djawadi", "Michael Giacchino", "Alan Silvestri", "James Horner", "Danny Elfman",
        "Thomas Bergersen", "Two Steps From Hell", "Audiomachine", "Brian Tyler", "Harry Gregson-Williams", "Jerry Goldsmith", "Bear McCreary", "Trent Reznor & Atticus Ross",
        "Vangelis", "Clint Mansell", "Max Richter", "Ludovico Einaudi", "Jozef Van Wissem", "Yann Tiersen", "Joe Hisaishi", "Nobuo Uematsu", "Yoko Shimomura", "Jeremy Soule",
        "Austin Wintory", "Lorne Balfe", "Junkie XL", "Steve Jablonsky", "Henry Mancini", "Bernard Herrmann", "Nino Rota", "Philip Glass", "Ludwig Goransson", "Mick Gordon",
        "Harry Potter Orchestra", "London Symphony Orchestra", "Royal Philharmonic Orchestra", "City of Prague Philharmonic Orchestra", "Hollywood Studio Symphony",
    ]),
];

/// The scenes of the genres, one each, drawn by the kit (`party_scenes::find`).
pub(crate) const SONGS: [Song; 9] = [
    // Rock: an amber arena. Stage lights fan from the ceiling, a crowd stands in silhouette along
    // the floor, steel-blue ground and film grain; the words sit low and bold.
    song(
        "genre-rock",
        "",
        look(0xFFF1D6, 0xF2E6CC, 0xB9B3A4, 0x8A9BA8, 0x15191D, 0x15191D, [0xE8A33D, 0x8FA3B3, 0xC4622D], 0x070605, Air::Grain, Type::Narrow),
        &[style(Kind::Slant)],
        &[style(Kind::Slant)],
        Stage::Low,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x1A1208, 0x4A3418], level: STEADY },
            Layer { paint: Paint::Beams { n: 4, from: Edge::Top, spread: 1.0, sweep: 0.05 }, colours: [0xFFD27A, 0xC98A2E], level: PEAKS },
            Layer { paint: Paint::Fog { n: 5, y: 0.7, size: 0.5, speed: 0.02 }, colours: [0x8FA3B3, 0x3A4650], level: Level { intro: 0.5, verse: 0.4, build: 0.5, chorus: 0.6, solo: 0.6, outro: 0.4 } },
            Layer { paint: Paint::Crowd { n: 16, height: 0.14 }, colours: [0x050403, 0x0A0806], level: STEADY },
            Layer { paint: Paint::Vignette { reach: 0.55 }, colours: [0x2A1C0A, 0x000000], level: STEADY },
        ],
    ),
    // Cold cut steel and a seam of red light.
    song(
        "genre-metal",
        "",
        look(0xF5F6F8, 0xE4E0DC, 0xB8B2AE, 0xFA534C, 0x120606, 0x120606, [0xC1272D, 0x8C8C8C, 0xFFFFFF], 0x050404, Air::Edge, Type::Heavy),
        &[style(Kind::Hinge)],
        &[style(Kind::Poster)],
        Stage::High,
        Exit::Fade,
        &[
            Layer { paint: Paint::Marble { veins: 28 }, colours: [0xA6B1BB, 0x413E43], level: STEADY },
            Layer { paint: Paint::Beams { n: 2, from: Edge::Right, spread: 0.3, sweep: 0.015 }, colours: [0xDC3627, 0x711008], level: PEAKS },
            Layer { paint: Paint::Vignette { reach: 0.35 }, colours: [0x1A0505, 0x000000], level: STEADY },
        ],
    ),
    // A matte studio with a single margin rule.
    song(
        "genre-hiphop",
        "",
        look(0xFEFEFF, 0xF5F5F0, 0xB5B5AE, 0xFF4F2E, 0x120A08, 0x120A08, [0xA7ABAF, 0x404853, 0xEDEFF3], 0x060606, Air::Edge, Type::Bold),
        &[style(Kind::Poster)],
        &[style(Kind::Poster)],
        Stage::Left,
        Exit::Drop,
        &[
            Layer { paint: Paint::Rules { n: 1, at: -0.86, gap: 0.0, across: false }, colours: [0x555962, 0x92979E], level: STEADY },
        ],
    ),
    // Pop: airy and luminous. Ribbons of pink and sky blue flow slowly over a soft violet-rose
    // sky, a pool of light behind the words; clean wide type in the middle.
    song(
        "genre-pop",
        "",
        look(0xFFFFFF, 0xFFE6F4, 0xC7B8F0, 0xFF7AC8, 0x2A0A3A, 0x2A0A3A, [0xFF7AC8, 0x7AD7FF, 0xFFE27A], 0x07040C, Air::Clear, Type::Wide),
        &[style(Kind::Flex)],
        &[style(Kind::Flex)],
        Stage::Whole,
        Exit::Closer,
        &[
            Layer { paint: Paint::Vignette { reach: 0.8 }, colours: [0x2A0A3A, 0x000000], level: STEADY },
        ],
    ),
    // A narrow horizon through smoked glass.
    song(
        "genre-electronic",
        "",
        look(0x4DF0FF, 0xDDE8FF, 0x9AA8D8, 0xB44DFF, 0x07021A, 0x07021A, [0x00E5FF, 0xB44DFF, 0xFF3DAA], 0x040310, Air::Edge, Type::Sign),
        &[style(Kind::Stardust)],
        &[style(Kind::Stardust)],
        Stage::Right,
        Exit::Back,
        &[
            Layer { paint: Paint::Sky { horizon: 0.55 }, colours: [0x0A0420, 0x3A0A5A], level: STEADY },
            Layer { paint: Paint::Rules { n: 2, at: 0.55, gap: 0.02, across: true }, colours: [0x00E5FF, 0xB44DFF], level: STEADY },
            Layer { paint: Paint::Scan { gap: 0.012 }, colours: [0x6A6AFF, 0xA0BEFF], level: STEADY },
            Layer { paint: Paint::Frame { rim: crate::party_scenes::Rim::Ticks, inset: 0.055 }, colours: [0x537993, 0x706FA5], level: STEADY },
        ],
    ),
    // Indie: a paper-warm room at dusk. Pools of lamp light, a warm haze drifting very slowly,
    // a few ruled lines like a notebook; the words are set in a serif and fade in and out.
    song(
        "genre-indie",
        "",
        look(0xFFE2B0, 0xF3E6D0, 0xB8A98F, 0xC98F5A, 0x1A120A, 0x1A120A, [0x7A5232, 0x4E5638, 0x6A5C48], 0x0A0705, Air::Haze, Type::Serif),
        &[style(Kind::FollowFocus)],
        &[style(Kind::Glide)],
        Stage::Whole,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x1E150C, 0x4A3220], level: STEADY },
            Layer { paint: Paint::Light { at: (-0.6, -0.3), r: 0.8 }, colours: [0xE0A060, 0x4A2A12], level: STEADY },
            Layer { paint: Paint::Light { at: (0.7, 0.4), r: 0.7 }, colours: [0xC98F5A, 0x3A2412], level: Level { intro: 0.6, verse: 0.5, build: 0.6, chorus: 0.8, solo: 0.8, outro: 0.5 } },
            Layer { paint: Paint::Fog { n: 4, y: 0.6, size: 0.5, speed: 0.01 }, colours: [0x6A5238, 0x2A1E12], level: STEADY },
        ],
    ),
    // Cinematic: a widescreen frame. Black bars above and below, tall lit windows in slate stone,
    // slow smoke along the floor; the words stand in the picture in one silver serif, one at a time.
    song(
        "genre-cinematic",
        "",
        look(0xE8EEF5, 0xC9D2DC, 0x96A2B0, 0xCAB99A, 0x080C10, 0x080C10, [0x8FA3B8, 0xD8C8A0, 0x4A5A6A], 0x04060A, Air::Haze, Type::Serif),
        &[style(Kind::Echo)],
        &[style(Kind::Echo)],
        Stage::Cinema,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x0A0F16, 0x2A3644], level: STEADY },
            Layer { paint: Paint::Arches { n: 5, height: 0.8 }, colours: [0x8FA3B8, 0x1A222C], level: STEADY },
            Layer { paint: Paint::Fog { n: 7, y: 0.6, size: 0.45, speed: 0.012 }, colours: [0x5A6A7A, 0x1A222C], level: STEADY },
            Layer { paint: Paint::Vignette { reach: 0.5 }, colours: [0x0A1018, 0x000000], level: STEADY },
            Layer { paint: Paint::Letterbox, colours: [0xD8C8A0, 0x000000], level: STEADY },
        ],
    ),
    song("genre-punk", "", look(0xFFF9E6, 0xE2DFD1, 0xBBB5A4, 0xE3B343, 0x161310, 0x171413, [0xB07836, 0x80362B, 0x716344], 0x100E0D, Air::Grain, Type::Heavy),
        &[style(Kind::Poster)], &[style(Kind::Slant)], Stage::Right, Exit::Fade, &[
            Layer { paint: Paint::Dots { size: 0.113 }, colours: [0xFFE6A5, 0xD6B076], level: STEADY },
            Layer { paint: Paint::Stripes { n: 3, angle: -0.31, speed: 0.0 }, colours: [0xC45A23, 0x955B1D], level: PEAKS },
        ]),
    song("genre-unknown", "", look(0xFFFFFF, 0xDFE3EB, 0xAFB8C6, 0xBCDFFF, 0x0C1013, 0x0A0D11, [0x759CC4, 0x583D78, 0x8B6E62], 0x080A0F, Air::Haze, Type::Bold),
        &[style(Kind::Glide)], &[style(Kind::Glide)], Stage::Whole, Exit::Fade, &[]),
];

/// A name as the table is read: letters and figures alone, without a leading "the".
fn key(name: &str) -> String {
    let k = squash(name);
    k.strip_prefix("the").filter(|r| r.len() > 2).map_or(k.clone(), str::to_string)
}

/// The artists of a credit ("A, B", "A & B", "A feat. B"), the whole credit first.
pub(crate) fn names(artist: &str) -> Vec<String> {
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
    static TABLE: OnceLock<HashMap<String, Genre>> = OnceLock::new();
    let table = TABLE.get_or_init(|| ARTISTS.iter().flat_map(|(g, list)| list.iter().map(|name| (key(name), *g))).collect());
    names(artist).iter().find_map(|n| table.get(&key(n)).copied())
}

pub fn tag(value: &str) -> Option<Genre> {
    let v = squash(value);
    let has = |parts: &[&str]| parts.iter().any(|p| v.contains(p));
    if matches!(v.as_str(), "ost" | "score" | "classical") || has(&["soundtrack", "cinematic", "orchestral", "anime", "filmscore"]) { Some(Cinematic) }
    else if has(&["grunge", "punk", "garagerock"]) { Some(Punk) }
    else if has(&["metal", "hardrock", "industrial"]) { Some(Metal) }
    else if has(&["lofi", "indie", "folk", "acoustic", "singersongwriter"]) { Some(Indie) }
    else if has(&["hiphop", "trap", "gangstarap"]) || v.ends_with("rap") { Some(HipHop) }
    else if has(&["electro", "edm", "synthwave", "phonk", "house", "dubstep", "techno", "trance", "drumandbass", "dnb"]) { Some(Electronic) }
    else if v == "aor" || v.ends_with("rock") || has(&["rockandroll", "classicrock"]) { Some(Rock) }
    else if v == "rb" || v.ends_with("randb") || v.ends_with("rnb") || has(&["pop", "rnb", "rhythmandblues", "soul"]) { Some(Pop) }
    else { None }
}

/// What the title says: a film's theme, a remix, an acoustic take.
fn of_title(title: &str) -> Option<Genre> {
    let t = title.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["anime ost", "main title", "soundtrack", " ost", "motion picture", "original score", "suite", "main theme", "orchestral"]) || t.ends_with(" theme") || t.contains(" theme ") {
        Some(Cinematic)
    } else if has(&["remix", "phonk", "synthwave", "extended mix", " vip", "club mix", "radio mix", "bootleg"]) {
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
    if let Some(g) = of_title(title) { return Some(g) }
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
    lyrics.and_then(of_pace).and_then(kept)
}

/// The style for a track when the player supplies no genre.
pub fn show(title: &str, artist: &str, lyrics: Option<&Lyrics>) -> Option<&'static Show> {
    genre(title, artist, lyrics).map(|g| &SONGS[g as usize].show)
}

pub fn select(title: &str, artist: &str, album: &str, length: Option<f32>, hints: [Option<Genre>; 2], lyrics: Option<&Lyrics>) -> &'static Show {
    let [track, playlist] = hints;
    let by_genre = |g: Genre| &SONGS[g as usize].show;
    crate::party_shows::recording(title, artist, length)
        .or_else(|| of_title(title).or(track).or_else(|| of_title(album)).map(by_genre))
        .or_else(|| show(title, artist, lyrics))
        .unwrap_or_else(|| by_genre(playlist.unwrap_or(Unknown)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyric_source::Line;
    use crate::party_scenes::find;
    use crate::party_styles::{BOXED, GLOW};

    const ALL: [Genre; 9] = [Rock, Metal, HipHop, Pop, Electronic, Indie, Cinematic, Punk, Unknown];

    fn lyrics(words_per_line: usize, step: f32, lines: usize) -> Lyrics {
        let lines = (0..lines).map(|i| {
            let at = i as f32 * 8.0;
            Line { at, text: "word ".repeat(words_per_line), words: (0..words_per_line).map(|w| (at + w as f32 * step, at + w as f32 * step + step * 0.9)).collect() }
        }).collect();
        Lyrics { lines, source: "own".into(), placed: true }
    }

    #[test]
    fn party_metadata_respects_recordings_and_credits() {
        for (name, expected) in [("AOR", Rock), ("Hard Rock", Metal), ("garage-rock", Punk),
            ("Hip Hop", HipHop), ("R&B", Pop), ("Dance-Pop", Pop), ("Phonk", Electronic),
            ("Lo-Fi", Indie), ("Anime OST", Cinematic)] {
            assert_eq!(tag(name), Some(expected), "{name}");
        }
        let pick = |artist, album, hints| select("A song", artist, album, None, hints, None).title;
        assert_eq!(pick("Nirvana", "", [None, Some(Rock)]), "genre-punk");
        assert_eq!(pick("Nirvana", "Original Soundtrack", [None; 2]), "genre-cinematic");
        assert_eq!(pick("Nirvana", "", [Some(Indie), None]), "genre-indie");
        assert_eq!(pick("", "", [None, tag("Jays Rock")]), "genre-rock");
        assert_eq!(pick("", "", [None; 2]), "genre-unknown");
        assert_eq!(select("Urgent", "Foreigner", "", Some(271.2), [Some(Pop); 2], None).title, "urgent");
    }

    #[test]
    fn the_table_finds_artists_as_players_write_them() {
        assert_eq!(genre("x", "AC/DC", None), Some(Rock));
        assert_eq!(genre("x", "Måneskin, Tom Morello", None), Some(Rock));
        assert_eq!(genre("x", "METALLICA", None), Some(Metal));
        assert_eq!(genre("x", "Selena Gomez & The Scene", None), Some(Pop));
        assert_eq!(genre("x", "Charlie Puth feat. Max Mustermann", None), Some(Pop));
        assert_eq!(genre("x", "Daryl Hall & John Oates", None), Some(Rock));
        assert_eq!(genre("x", "The Clash", None), Some(Punk));
        assert_eq!(genre("x", "Eminem", None), Some(HipHop));
        assert_eq!(genre("x", "Tame Impala, JENNIE", None), Some(Indie));
        for artist in ["Kordhell", "INTERWORLD", "DVRST", "HOME", "The Glitch Mob", "Noisestorm"] {
            assert_eq!(genre("x", artist, None), Some(Electronic));
        }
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
                assert!(!GLOW.contains(&shot.0) && !BOXED.contains(&shot.0), "{name}: {:?}", shot.0);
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
