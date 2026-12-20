//! The party lyrics of a song with no show of its own, by its genre (2026-12-20): what kind of
//! music it is, read from its artist (a table of artists), else from its title and its words, and
//! kept per artist once found; and for each genre a scene of the kit (`party_scenes`) with its
//! own type, colours, layout and pace. A song whose genre is not found keeps the styles in turn.

use crate::lyric_source::Lyrics;
use crate::party_scenes::{look, song, Layer, Level, Paint, Rim, Song, Edge, STEADY, PEAKS};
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

/// The scenes of the genres, one each, drawn by the kit (`party_scenes::find`).
pub(crate) const SONGS: [Song; 7] = [
    // Rock: an amber arena. Stage lights fan from the ceiling, a crowd stands in silhouette along
    // the floor, steel-blue ground and film grain; the words sit low and bold.
    song(
        "genre-rock",
        "",
        look(0xFFC24D, 0xF2E6CC, 0xB9B3A4, 0x8A9BA8, 0x15191D, 0x15191D, [0xE8A33D, 0x8FA3B3, 0xC4622D], 0x070605, Air::Grain, Type::Narrow),
        &[style(Kind::Slant)],
        &[style(Kind::Slant)],
        Stage::Low,
        Exit::Slide,
        &[
            Layer { paint: Paint::Sky { horizon: 0.8 }, colours: [0x1A1208, 0x4A3418], level: STEADY },
            Layer { paint: Paint::Beams { n: 4, from: Edge::Top, spread: 1.0, sweep: 0.05 }, colours: [0xFFD27A, 0xC98A2E], level: PEAKS },
            Layer { paint: Paint::Fog { n: 5, y: 0.7, size: 0.5, speed: 0.02 }, colours: [0x8FA3B3, 0x3A4650], level: Level { intro: 0.5, verse: 0.4, build: 0.5, chorus: 0.6, solo: 0.6, outro: 0.4 } },
            Layer { paint: Paint::Crowd { n: 22, height: 0.14 }, colours: [0x050403, 0x0A0806], level: STEADY },
            Layer { paint: Paint::Vignette { reach: 0.55 }, colours: [0x2A1C0A, 0x000000], level: STEADY },
        ],
    ),
    // Metal: ash and crimson. A cold dark, jagged ridges, slow crimson shards cut across the
    // dark and black fog about the foot; the words stand high in heavy capitals, hard and still.
    song(
        "genre-metal",
        "",
        look(0xFF3B30, 0xE4E0DC, 0xB8B2AE, 0xE0302A, 0x120606, 0x120606, [0xC1272D, 0x8C8C8C, 0xFFFFFF], 0x050404, Air::Edge, Type::Heavy),
        &[style(Kind::Hinge)],
        &[style(Kind::Poster)],
        Stage::High,
        Exit::Fade,
        &[
            Layer { paint: Paint::Sky { horizon: 0.9 }, colours: [0x0C0707, 0x3A0A0A], level: STEADY },
            Layer { paint: Paint::Ridge { horizon: 0.95, height: 0.35, rough: 1.0, speed: 0.004, rows: 3 }, colours: [0x1A0808, 0x050303], level: STEADY },
            Layer { paint: Paint::Stripes { n: 3, angle: 0.55, speed: 0.004 }, colours: [0x5A1212, 0x1A0606], level: STEADY },
            Layer { paint: Paint::Fog { n: 6, y: 0.85, size: 0.5, speed: 0.015 }, colours: [0x5A1010, 0x1A0505], level: Level { intro: 0.6, verse: 0.5, build: 0.7, chorus: 0.9, solo: 0.9, outro: 0.5 } },
            Layer { paint: Paint::Vignette { reach: 0.35 }, colours: [0x1A0505, 0x000000], level: STEADY },
        ],
    ),
    // Hip-Hop: an editorial page. Broad flat diagonal fields, ruled lines and a print of dots, no
    // scenery that moves; the whole line stands flush left in bold capitals, the sung word lit.
    song(
        "genre-hiphop",
        "",
        look(0xFFE14D, 0xF5F5F0, 0xB5B5AE, 0xFF4F2E, 0x120A08, 0x120A08, [0xFFE14D, 0xFF4F2E, 0xF5F5F0], 0x060606, Air::Edge, Type::Bold),
        &[style(Kind::Poster)],
        &[style(Kind::Poster)],
        Stage::Left,
        Exit::Drop,
        &[
            Layer { paint: Paint::Stripes { n: 2, angle: 0.4, speed: 0.003 }, colours: [0x4A3A1C, 0x1A120A], level: STEADY },
            Layer { paint: Paint::Rules { n: 6, at: -0.8, gap: 0.32, across: true }, colours: [0x6A6A66, 0x8A8A84], level: STEADY },
            Layer { paint: Paint::Rules { n: 3, at: -0.9, gap: 0.12, across: false }, colours: [0xFFE14D, 0x6A6A66], level: STEADY },
            Layer { paint: Paint::Dots { size: 0.05 }, colours: [0xFFE14D, 0x6A6A66], level: Level { intro: 0.4, verse: 0.2, build: 0.3, chorus: 0.3, solo: 0.5, outro: 0.3 } },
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
            Layer { paint: Paint::Sky { horizon: 0.7 }, colours: [0x3A1F6A, 0x9A4A8A], level: STEADY },
            Layer { paint: Paint::Ribbons { n: 4, y: 0.1, waves: 1.4, speed: 0.04 }, colours: [0xFF7AC8, 0x7AD7FF], level: Level { intro: 0.8, verse: 0.5, build: 0.7, chorus: 1.0, solo: 1.0, outro: 0.6 } },
            Layer { paint: Paint::Light { at: (0.0, 0.0), r: 0.9 }, colours: [0xFFB8E4, 0x6A2A7A], level: STEADY },
            Layer { paint: Paint::Vignette { reach: 0.8 }, colours: [0x2A0A3A, 0x000000], level: STEADY },
        ],
    ),
    // Electronic: a night grid. A neon horizon with a banded sun low at the left, a floor of lines running slowly
    // to the eye, scan lines and hairlines in cyan and violet, nothing that flashes.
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
            Layer { paint: Paint::Sun { at: (-0.62, 0.05), r: 0.3, bands: 6 }, colours: [0xFF3DAA, 0xFFB000], level: STEADY },
            Layer { paint: Paint::Grid { horizon: 0.55, speed: 0.15, cells: 14 }, colours: [0x00E5FF, 0xB44DFF], level: STEADY },
            Layer { paint: Paint::Rules { n: 2, at: 0.55, gap: 0.02, across: true }, colours: [0x00E5FF, 0xB44DFF], level: STEADY },
            Layer { paint: Paint::Scan { gap: 0.012 }, colours: [0x6A6AFF, 0x000000], level: STEADY },
            Layer { paint: Paint::Frame { rim: Rim::Ticks, inset: 0.05 }, colours: [0x00E5FF, 0xB44DFF], level: STEADY },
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
            Layer { paint: Paint::Rules { n: 5, at: -0.6, gap: 0.3, across: true }, colours: [0x8A7458, 0x6A5840], level: Level { intro: 0.4, verse: 0.3, build: 0.3, chorus: 0.3, solo: 0.4, outro: 0.3 } },
            Layer { paint: Paint::Fog { n: 4, y: 0.6, size: 0.5, speed: 0.01 }, colours: [0x6A5238, 0x2A1E12], level: STEADY },
        ],
    ),
    // Cinematic: a widescreen frame. Black bars above and below, tall lit windows in slate stone,
    // slow smoke along the floor; the words stand in the picture in one silver serif, one at a time.
    song(
        "genre-cinematic",
        "",
        look(0xE8EEF5, 0xC9D2DC, 0x96A2B0, 0x6A7A8A, 0x080C10, 0x080C10, [0x8FA3B8, 0xD8C8A0, 0x4A5A6A], 0x04060A, Air::Haze, Type::Serif),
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

/// The show of the song's genre, for a song with no show of its own. (Asked for every frame: the
/// answer for the song that plays is kept until another plays or its words come.)
pub fn show(title: &str, artist: &str, lyrics: Option<&Lyrics>) -> Option<&'static Show> {
    static LAST: Mutex<Option<(String, String, bool, Option<Genre>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let genre = match &*last {
        Some((t, a, words, kept)) if t == title && a == artist && *words == lyrics.is_some() => *kept,
        _ => {
            let found = genre(title, artist, lyrics);
            *last = Some((title.into(), artist.into(), lyrics.is_some(), found));
            found
        }
    };
    SONGS.get(genre? as usize).map(|s| &s.show)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyric_source::Line;
    use crate::party_scenes::find;
    use crate::party_styles::{BOXED, GLOW};

    const ALL: [Genre; 7] = [Rock, Metal, HipHop, Pop, Electronic, Indie, Cinematic];

    fn lyrics(words_per_line: usize, step: f32, lines: usize) -> Lyrics {
        let lines = (0..lines).map(|i| {
            let at = i as f32 * 8.0;
            Line { at, text: "word ".repeat(words_per_line), words: (0..words_per_line).map(|w| (at + w as f32 * step, at + w as f32 * step + step * 0.9)).collect() }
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
